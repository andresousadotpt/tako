use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::bot::{BotRunState, ConfigChange};
use tako_protocol::types::SessionId;

use crate::arm_methods;
use crate::bots::watch::{self, Change, Seen};
use crate::bots::{self, Stretch, Watched, confine, record};
use crate::daemon::Daemon;
use crate::git::commit::commit_all;
use crate::git::hooks::Hooks;

const LONGEST_TITLE: usize = 72;
const STILL_RUNS: &str = "A program that the bot started still runs.";
const TAKO_STOPPED: &str = "tako stopped while it worked.";

pub struct Ending {
    state: BotRunState,
    why: Option<String>,
}

impl Ending {
    pub fn done() -> Ending {
        Ending {
            state: BotRunState::Done,
            why: None,
        }
    }

    pub fn stopped() -> Ending {
        Ending {
            state: BotRunState::Stopped,
            why: None,
        }
    }

    pub fn asked() -> Ending {
        Ending {
            state: BotRunState::Stuck,
            why: None,
        }
    }

    pub fn stuck(why: String) -> Ending {
        Ending {
            state: BotRunState::Stuck,
            why: Some(why),
        }
    }

    pub fn failed(why: String) -> Ending {
        Ending {
            state: BotRunState::Failed,
            why: Some(why),
        }
    }
}

pub async fn finish(daemon: &Arc<Daemon>, stretch: &Stretch, ending: Ending) {
    let Some(watched) = daemon.bots().ends(stretch) else {
        return;
    };
    let session = &stretch.run;
    arm_methods::end_arms_of_a_bot(daemon, session).await;
    let left_nothing_running = end_what_it_left_running(daemon, session).await;
    let config_changes = match watched {
        Some(watched) => config_changes(daemon, watched).await,
        None => Vec::new(),
    };
    let committed = match ending.state {
        BotRunState::Done => commit(daemon, session).await,
        _ => Ok(None),
    };
    let now = daemon.config().clock.now().timestamp().to_string();
    let known_values = daemon.secret_values();
    daemon.change_bot_run(session, |record| {
        record.state = ending.state;
        record.why = ending
            .why
            .map(|why| tako_redact::redact(&why, &known_values));
        record.ended = Some(now);
        record.config_changes.extend(config_changes);
        if !left_nothing_running {
            record.add_problem(STILL_RUNS.to_string());
        }
        match committed {
            Ok(commit) => record.commit = commit,
            Err(why) => record.add_problem(format!("tako can't commit the changes: {why}")),
        }
    });
    daemon.bot_run_ended();
    bots::changed(daemon);
}

async fn end_what_it_left_running(daemon: &Daemon, session: &SessionId) -> bool {
    let file = daemon.session_file(session).ok();
    let run = file.as_ref().and_then(record::shown);
    match run.and_then(|run| run.work) {
        Some(work) => confine::end_what_left_the_group(&work.folder).await,
        None => true,
    }
}

async fn config_changes(daemon: &Daemon, watched: Watched) -> Vec<ConfigChange> {
    let Watched { files, before } = watched;
    let known_values = daemon.secret_values();
    let compared = tokio::task::spawn_blocking(move || {
        let after = watch::read(&files);
        let changes = watch::changes(&before, &after).into_iter();
        changes.map(|change| shown(change, &known_values)).collect()
    });
    compared.await.unwrap_or_default()
}

fn shown(change: Change, known_values: &[String]) -> ConfigChange {
    let text = |seen: Seen| {
        let text = match seen {
            Seen::Missing => return None,
            Seen::Value(Value::String(text)) => text,
            Seen::Value(value) => serde_json::to_string_pretty(&value).unwrap_or_default(),
            Seen::Unreadable(reason) => reason,
        };
        Some(tako_redact::redact(&text, known_values))
    };
    ConfigChange {
        file: change.file,
        field: change.pointer,
        before: text(change.before),
        after: text(change.after),
    }
}

async fn commit(daemon: &Arc<Daemon>, session: &SessionId) -> Result<Option<String>, String> {
    let file = daemon
        .session_file(session)
        .map_err(|error| error.message)?;
    let worktree = file.arms.last().and_then(|arm| arm.worktree().cloned());
    let (Some(record), Some(worktree)) = (file.bot, worktree) else {
        return Ok(None);
    };
    let message = commit_message(
        &record.bot.name,
        record.report.as_deref().unwrap_or_default(),
    );
    let git = daemon.git().await;
    let base = worktree.base.clone();
    let folder: PathBuf = worktree.worktree;
    let committed =
        tokio::task::spawn_blocking(move || commit_all(&git, &folder, &message, Hooks::Off)).await;
    let head = committed
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    Ok((head != base).then_some(head))
}

fn commit_message(bot: &str, report: &str) -> String {
    let first = report
        .lines()
        .map(|line| line.trim_start_matches(['#', '-', '*', ' ']).trim_end())
        .find(|line| !line.is_empty());
    let Some(first) = first else {
        return format!("Work by the bot {bot}");
    };
    if first.chars().count() <= LONGEST_TITLE {
        let title = first.trim_end_matches('.');
        return format!("{title}\n\n{}", report.trim());
    }
    format!("Work by the bot {bot}\n\n{}", report.trim())
}

pub fn left_by_a_stopped_takod(daemon: &Daemon) {
    for session in daemon.working_bot_runs() {
        daemon.change_bot_run(&session, |record| {
            record.state = BotRunState::Stopped;
            record.why = Some(TAKO_STOPPED.to_string());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_of_the_report_names_the_commit() {
        let report = "## Fixed the flaky upload test.\n\nIt raced with the timer.\n";
        assert_eq!(
            commit_message("fix-ci", report),
            "Fixed the flaky upload test\n\n## Fixed the flaky upload test.\n\nIt raced with the timer."
        );
    }

    #[test]
    fn a_long_first_line_stays_in_the_body() {
        let report = "a".repeat(LONGEST_TITLE + 1);
        assert_eq!(
            commit_message("fix-ci", &report),
            format!("Work by the bot fix-ci\n\n{report}")
        );
        assert_eq!(commit_message("fix-ci", "\n"), "Work by the bot fix-ci");
    }
}
