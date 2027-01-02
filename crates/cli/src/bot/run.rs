use std::ffi::OsStr;
use std::path::Path;
use std::thread;
use std::time::Duration;

use tako_protocol::Client;
use tako_protocol::bot::{
    Bot, BotAnswerParams, BotQuestion, BotRun, BotRunState, BotWork, ConfigChange, Refusal,
};
use tako_protocol::types::SessionId;

use super::repo_folder;
use crate::Cli;
use crate::check::without_control_codes;
use crate::connect::{connect, say_hello};
use crate::failure::Failure;

const POLL: Duration = Duration::from_millis(500);
const NOT_TEXT: &str = "Your answer isn't text that tako can read.";
const COMMIT_LETTERS: usize = 7;

pub fn run(cli: &mut Cli, name: &OsStr) -> Result<(), Failure> {
    let client = connect(cli)?;
    say_hello(&client)?;
    let listed = client.list_bots()?.bots;
    let bot = pick(&listed, name, &cli.current_folder)?;
    let run = client.run_bot(&bot.id)?.run;
    say(cli, &works(&bot.id.name))?;
    follow(cli, &client, bot, &run)
}

pub fn answer(cli: &mut Cli, name: &OsStr, answer: &OsStr) -> Result<(), Failure> {
    let client = connect(cli)?;
    say_hello(&client)?;
    let listed = client.list_bots()?.bots;
    let bot = pick(&listed, name, &cli.current_folder)?;
    let runs = client.bot_runs(&bot.id)?.runs.into_iter();
    let run = runs
        .map(|run| (run.run, run.state))
        .find(|(_, state)| *state == BotRunState::Stuck);
    let Some((run, _)) = run else {
        let message = format!("{} doesn't wait for an answer.", bot.id.name);
        return Err(Failure::new(message));
    };
    let answer = answer.to_str().ok_or_else(|| Failure::new(NOT_TEXT))?;
    client.answer_bot(&BotAnswerParams {
        run: run.clone(),
        answer: answer.to_string(),
    })?;
    say(cli, &works(&bot.id.name))?;
    follow(cli, &client, bot, &run)
}

fn follow(cli: &mut Cli, client: &Client, bot: &Bot, run: &SessionId) -> Result<(), Failure> {
    let ended = until_it_ends(client, bot, run)?;
    say(cli, &report(&bot.id.name, &ended))?;
    match ended.state {
        BotRunState::Done => Ok(()),
        _ => Err(Failure::new(why_not_done(&bot.id.name, &ended))),
    }
}

pub fn stop(cli: &mut Cli, name: &OsStr) -> Result<(), Failure> {
    let client = connect(cli)?;
    say_hello(&client)?;
    let listed = client.list_bots()?.bots;
    let bot = pick(&listed, name, &cli.current_folder)?;
    client.stop_bot(&bot.id)?;
    say(cli, &format!("{} stopped.\n", bot.id.name))
}

pub fn say(cli: &mut Cli, text: &str) -> Result<(), Failure> {
    write!(cli.output, "{}", without_control_codes(text))?;
    Ok(cli.output.flush()?)
}

fn works(name: &str) -> String {
    format!(
        "{name} works. It goes on when you close this. To stop it, run `tako bot stop {name}`.\n"
    )
}

pub fn pick<'a>(bots: &'a [Bot], name: &OsStr, current: &Path) -> Result<&'a Bot, Failure> {
    let named: Vec<&Bot> = bots
        .iter()
        .filter(|bot| name == bot.id.name.as_str())
        .collect();
    let of_this_repo = named
        .iter()
        .find(|bot| repo_folder(bot).is_some_and(|repo| current.starts_with(repo)));
    let global = || named.iter().find(|bot| bot.id.repo.is_none());
    if let Some(bot) = of_this_repo.or_else(global) {
        return Ok(bot);
    }
    let name = name.display();
    match named.as_slice() {
        [only] => Ok(only),
        [] => Err(Failure::new(format!(
            "No bot is named {name}. `tako bot list` shows your bots."
        ))),
        _ => Err(Failure::new(format!(
            "More than one repo has a bot named {name}. Run this in the folder of the repo you mean."
        ))),
    }
}

fn until_it_ends(client: &Client, bot: &Bot, run: &SessionId) -> Result<BotRun, Failure> {
    loop {
        let mut runs = client.bot_runs(&bot.id)?.runs.into_iter();
        let own = runs
            .find(|one| one.run == *run)
            .ok_or_else(|| Failure::new(format!("tako has no such run of {}.", bot.id.name)))?;
        if own.state != BotRunState::Working {
            return Ok(own);
        }
        thread::sleep(POLL);
    }
}

fn report(name: &str, run: &BotRun) -> String {
    let parts = [
        run.report.as_ref().map(|report| format!("{report}\n")),
        run.question.as_ref().map(asked),
        run.work.as_ref().and_then(left_in),
        run.work.as_ref().and_then(opened),
        list("Problems", run.problems.iter().cloned()),
        list("tako refused", run.refusals.iter().map(refused)),
        list(
            &format!("{name} changed your agent's config. Look at it before you run a bot again"),
            run.config_changes.iter().map(changed),
        ),
        run.only_the_agents_sandbox
            .as_ref()
            .map(|why| format!("It ran in its agent's own sandbox, not in tako's: {why}\n")),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    if parts.is_empty() {
        return String::new();
    }
    format!("\n{}", parts.join("\n"))
}

fn asked(question: &BotQuestion) -> String {
    let choices = question.choices.iter();
    let choices: Vec<String> = choices.map(|choice| format!("- {choice}\n")).collect();
    format!("{}\n{}", question.text, choices.concat())
}

fn left_in(work: &BotWork) -> Option<String> {
    let commit: String = work.commit.as_ref()?.chars().take(COMMIT_LETTERS).collect();
    let branch = work.branch.as_deref()?;
    Some(format!("Changes: {commit} on {branch}\n"))
}

fn opened(work: &BotWork) -> Option<String> {
    let url = work.pull_request.as_ref()?;
    Some(format!("Draft pull request: {url}\n"))
}

fn list(title: &str, lines: impl Iterator<Item = String>) -> Option<String> {
    let lines: Vec<String> = lines.map(|line| format!("- {line}\n")).collect();
    (!lines.is_empty()).then(|| format!("{title}:\n{}", lines.concat()))
}

fn refused(refusal: &Refusal) -> String {
    match refusal.allowed_by.as_slice() {
        [] => refusal.what.clone(),
        rules => format!("{} (to allow it: {})", refusal.what, rules.join(", ")),
    }
}

fn changed(change: &ConfigChange) -> String {
    let shown = |value: &Option<String>| value.clone().unwrap_or_else(|| "nothing".to_string());
    format!(
        "{} in {}: from {} to {}",
        change.field,
        change.file.display(),
        shown(&change.before),
        shown(&change.after)
    )
}

fn why_not_done(name: &str, run: &BotRun) -> String {
    let state = match run.state {
        BotRunState::Stopped => "was stopped",
        BotRunState::Failed | BotRunState::Working | BotRunState::Stuck | BotRunState::Done => {
            "failed"
        }
    };
    if run.state == BotRunState::Stuck {
        let why = run.why.as_deref().unwrap_or("It needs your answer.");
        return without_control_codes(&format!(
            "{name} is stuck: {why} To go on, run `tako bot answer {name} \"your answer\"`."
        ));
    }
    match &run.why {
        Some(why) => without_control_codes(&format!("{name} {state}: {why}")),
        None => format!("{name} {state}."),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::bot::{BotChanges, BotContent, BotId, StartedBy};
    use tako_protocol::storage::{FileError, RepoId};

    use super::*;

    fn bot(repo: Option<&str>) -> Bot {
        let folder = repo.map_or("/home/example".to_string(), |repo| {
            format!("/home/example/{repo}")
        });
        let path = PathBuf::from(format!("{folder}/.tako/bots/triage.md"));
        Bot {
            id: BotId {
                repo: repo.map(|repo| RepoId(format!("github.com/acme/{repo}"))),
                name: "triage".to_string(),
            },
            content: BotContent::Error(FileError {
                path: path.clone(),
                line: None,
                column: None,
                message: String::new(),
            }),
            path,
            on: true,
            waits_in_line: false,
            newest: None,
            paused: None,
            cant_check: None,
            missing_server: None,
            webhook: None,
        }
    }

    fn picked(bots: &[Bot], folder: &str) -> Result<Bot, String> {
        pick(bots, OsStr::new("triage"), Path::new(folder))
            .cloned()
            .map_err(|failure| failure.message)
    }

    #[test]
    fn the_repo_you_are_in_comes_before_your_global_bot() {
        let bots = [bot(None), bot(Some("api")), bot(Some("web"))];
        assert_eq!(picked(&bots, "/home/example/web/src").unwrap(), bots[2]);
        assert_eq!(picked(&bots, "/home/example").unwrap(), bots[0]);
    }

    #[test]
    fn a_name_that_two_repos_share_needs_the_repos_folder() {
        let bots = [bot(Some("api")), bot(Some("web"))];
        assert_eq!(picked(&bots[..1], "/").unwrap(), bots[0]);
        let message = picked(&bots, "/").unwrap_err();
        assert!(message.starts_with("More than one repo"), "{message}");
        let message = picked(&[], "/").unwrap_err();
        assert!(message.starts_with("No bot is named triage."), "{message}");
    }

    fn ended(state: BotRunState) -> BotRun {
        BotRun {
            run: SessionId("triage-2026-12-31-0900".to_string()),
            started_by: StartedBy::You,
            started: "2026-12-31T09:00:00Z".to_string(),
            ended: None,
            state,
            report: None,
            why: None,
            question: None,
            problems: Vec::new(),
            refusals: Vec::new(),
            only_the_agents_sandbox: None,
            config_changes: Vec::new(),
            work: None,
        }
    }

    #[test]
    fn a_report_lists_only_what_there_is() {
        let run = BotRun {
            report: Some("Sorted 3 issues.".to_string()),
            work: Some(BotWork {
                folder: PathBuf::from("/home/example/api"),
                branch: Some("tako/triage/2026-12-31-0900".to_string()),
                commit: Some("1a2b3c4d5e6f".to_string()),
                changes: Some(BotChanges {
                    commits: 1,
                    files: 3,
                }),
                pull_request: Some("https://github.com/acme/api/pull/12".to_string()),
                pull_request_ended: None,
            }),
            refusals: vec![
                Refusal {
                    what: "git push".to_string(),
                    allowed_by: Vec::new(),
                },
                Refusal {
                    what: "npm test".to_string(),
                    allowed_by: vec!["run(npm test *)".to_string()],
                },
            ],
            ..ended(BotRunState::Done)
        };
        assert_eq!(
            report("triage", &run),
            "\nSorted 3 issues.\n\nChanges: 1a2b3c4 on tako/triage/2026-12-31-0900\n\nDraft pull request: https://github.com/acme/api/pull/12\n\ntako refused:\n- git push\n- npm test (to allow it: run(npm test *))\n"
        );
        assert_eq!(report("triage", &ended(BotRunState::Done)), "");
    }

    #[test]
    fn a_run_that_isnt_done_says_why() {
        let stuck = BotRun {
            why: Some("I stopped making progress.".to_string()),
            ..ended(BotRunState::Stuck)
        };
        assert_eq!(
            why_not_done("triage", &stuck),
            "triage is stuck: I stopped making progress. To go on, run `tako bot answer triage \"your answer\"`."
        );
        let asks = BotRun {
            question: Some(BotQuestion {
                text: "Which branch?".to_string(),
                choices: vec!["main".to_string(), "release".to_string()],
            }),
            ..ended(BotRunState::Stuck)
        };
        assert_eq!(
            report("triage", &asks),
            "\nWhich branch?\n- main\n- release\n"
        );
        assert!(
            why_not_done("triage", &asks).starts_with("triage is stuck: It needs your answer.")
        );
        let stopped = ended(BotRunState::Stopped);
        assert_eq!(why_not_done("triage", &stopped), "triage was stopped.");
    }
}
