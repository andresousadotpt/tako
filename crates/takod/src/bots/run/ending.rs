use std::sync::Arc;

use serde_json::Value;
use tako_protocol::bot::{BotChanges, BotId, BotRunState, ConfigChange};
use tako_protocol::types::SessionId;

use super::memory;
use super::old::delete_old_runs;
use crate::arm_methods;
use crate::bots::memory::cleanup::clean_up_when_due;
use crate::bots::record::BotRecord;
use crate::bots::report::first_line;
use crate::bots::watch::{self, Change, Seen};
use crate::bots::{self, Stretch, Watched, confine, found, record};
use crate::daemon::Daemon;
use crate::git::hooks::Hooks;
use crate::git::{GitError, commit};
use crate::notifications::Event;
use crate::pull_requests::of_a_bot;
use crate::sessions::file::SessionFile;
use crate::worktrees::Worktree;

const LONGEST_TITLE: usize = 72;
const STILL_RUNS: &str = "A program that the bot started still runs.";
const OTHER_BRANCH: &str = "The worktree isn't on the bot's branch.";
const CHANGED_ITS_AGENT: &str = "It changed the config of your agent, so tako paused it. Look at the change in its last run, then start it again.";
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
    daemon.runs().forget(session);
    arm_methods::end_arms_of_a_bot(daemon, session).await;
    let left_nothing_running = end_what_it_left_running(daemon, session).await;
    let config_changes = match watched {
        Some(watched) => config_changes(daemon, watched).await,
        None => Vec::new(),
    };
    let changed_its_agent = !config_changes.is_empty();
    if let Some(bot) = bot_of(daemon, session).filter(|_| changed_its_agent) {
        bots::pause(daemon, &bot, CHANGED_ITS_AGENT);
    }
    let kept = match ending.state {
        BotRunState::Done => keep(daemon, session).await,
        _ => Kept::default(),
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
        if let Some((commit, changes)) = kept.commit {
            record.commit = Some(commit);
            record.changes = Some(changes);
        }
        record.pull_request = kept.pull_request.or(record.pull_request.take());
        if let Some(problem) = kept.problem {
            record.add_problem(problem);
        }
    });
    memory::save_the_run(daemon, session).await;
    let record = daemon.session_file(session).ok().and_then(|file| file.bot);
    daemon.bot_run_ended();
    bots::changed(daemon);
    if let Some(record) = record {
        if !changed_its_agent {
            tell_how_it_ended(daemon, &record).await;
        }
        delete_old_runs(daemon, &record.bot).await;
        let daemon = Arc::clone(daemon);
        tokio::spawn(async move { clean_up_when_due(&daemon, &record.bot).await });
    }
}

fn bot_of(daemon: &Daemon, session: &SessionId) -> Option<BotId> {
    Some(daemon.session_file(session).ok()?.bot?.bot)
}

async fn tell_how_it_ended(daemon: &Arc<Daemon>, record: &BotRecord) {
    let (bot, why) = (&record.bot, record.why.as_deref());
    let event = match record.state {
        BotRunState::Working | BotRunState::Stopped => return,
        BotRunState::Failed => Event::bot_failed(bot, why),
        BotRunState::Stuck => {
            let question = record.question.as_ref();
            let question = question.map(|question| question.text.as_str());
            Event::bot_is_stuck(bot, question.or(why))
        }
        BotRunState::Done => {
            let found = found::one(daemon, bot).await.ok();
            let reports = found.and_then(|found| found.read.ok()?.reports);
            let report = record.report.as_deref().and_then(first_line);
            Event::bot_is_done(bot, report.unwrap_or_default(), reports)
        }
    };
    daemon.notifications().tell(event);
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

#[derive(Default)]
struct Kept {
    commit: Option<(String, BotChanges)>,
    pull_request: Option<String>,
    problem: Option<String>,
}

async fn keep(daemon: &Arc<Daemon>, session: &SessionId) -> Kept {
    let mut kept = Kept::default();
    let file = daemon.session_file(session).ok();
    let Some((record, worktree)) = file.and_then(what_it_worked_on) else {
        return kept;
    };
    match commit(daemon, &record, &worktree).await {
        Ok(commit) => kept.commit = commit,
        Err(why) => {
            kept.problem = Some(format!("tako can't commit the changes: {why}"));
            return kept;
        }
    }
    if let Some(text) = &record.asked_for {
        match of_a_bot::open(daemon, session, &worktree.worktree, text).await {
            Ok(url) => kept.pull_request = Some(url),
            Err(why) => kept.problem = Some(format!("tako can't open the pull request: {why}")),
        }
    }
    kept
}

fn what_it_worked_on(file: SessionFile) -> Option<(BotRecord, Worktree)> {
    let worktree = record::own_arm(&file)?.worktree()?.clone();
    Some((file.bot?, worktree))
}

async fn commit(
    daemon: &Arc<Daemon>,
    record: &BotRecord,
    worktree: &Worktree,
) -> Result<Option<(String, BotChanges)>, String> {
    let message = commit_message(
        &record.bot.name,
        record.report.as_deref().unwrap_or_default(),
    );
    let git = daemon.git().await;
    let base = worktree.base.clone();
    let (folder, branch) = (worktree.worktree.clone(), worktree.branch.clone());
    let committed = tokio::task::spawn_blocking(move || {
        let said = |error: GitError| error.to_string();
        if commit::branch(&git, &folder).map_err(said)? != Some(branch) {
            return Err(OTHER_BRANCH.to_string());
        }
        let head = commit::commit_all(&git, &folder, &message, Hooks::Off).map_err(said)?;
        if head == base {
            return Ok(None);
        }
        let (commits, files) = commit::count_since(&git, &folder, &base).map_err(said)?;
        Ok(Some((head, BotChanges { commits, files })))
    });
    committed.await.map_err(|error| error.to_string())?
}

fn commit_message(bot: &str, report: &str) -> String {
    let Some(first) = first_line(report) else {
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
