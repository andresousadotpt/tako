pub mod run;
pub mod webhook;

use std::path::Path;

use tako_protocol::bot::{Bot, BotContent, BotTrigger, BotsToReview};

use crate::Cli;
use crate::check::{count, problem, without_control_codes};
use crate::connect::{connect, say_hello};
use crate::failure::Failure;

const NO_BOTS: &str =
    "No bots yet. A bot is a Markdown file in ~/.tako/bots/, or in .tako/bots/ of a repo.";
const FOLDERS_ABOVE_A_REPO_BOT: usize = 3;
const MINUTE_MS: u64 = 60_000;
const UNITS: [(&str, u64); 3] = [
    ("day", 24 * 60 * MINUTE_MS),
    ("hour", 60 * MINUTE_MS),
    ("minute", MINUTE_MS),
];

pub fn list(cli: &mut Cli) -> Result<(), Failure> {
    let client = connect(cli)?;
    say_hello(&client)?;
    let listed = client.list_bots()?;
    if listed.bots.is_empty() && listed.not_trusted.is_empty() {
        writeln!(cli.output, "{NO_BOTS}")?;
    }
    for bot in &listed.bots {
        writeln!(cli.output, "{}", without_control_codes(&line_of(bot)))?;
    }
    for repo in &listed.not_trusted {
        writeln!(cli.output, "{}", without_control_codes(&to_review(repo)))?;
    }
    Ok(())
}

fn line_of(bot: &Bot) -> String {
    let name = name_of(bot);
    match &bot.content {
        BotContent::Error(error) => format!("{name}: {}", problem(error, "error")),
        BotContent::Fields(_) if !bot.on => format!("{name}: off"),
        BotContent::Fields(_) if let Some(why) = &bot.paused => format!("{name}: paused. {why}"),
        BotContent::Fields(_) if let Some(cant) = &bot.cant_check => {
            format!("{name}: can't check. {}", cant.why)
        }
        BotContent::Fields(_) if let Some(why) = needs_for_its_webhook(bot) => {
            format!("{name}: {why}")
        }
        BotContent::Fields(fields) if bot.waits_in_line => {
            format!("{name}: waits for its turn, {}", starts(&fields.trigger))
        }
        BotContent::Fields(fields) => format!("{name}: {}", starts(&fields.trigger)),
    }
}

fn needs_for_its_webhook(bot: &Bot) -> Option<String> {
    let webhook = bot.webhook.as_ref()?;
    match &webhook.cant_listen {
        Some(why) => Some(format!("can't listen. {why}")),
        None if !webhook.has_secret => Some(format!(
            "needs a secret for its webhook. Run `tako bot webhook {}`.",
            bot.id.name
        )),
        None => None,
    }
}

fn name_of(bot: &Bot) -> String {
    let name = &bot.id.name;
    match repo_folder(bot) {
        Some(folder) => format!("{name} in {}", folder.display()),
        None => format!("{name} (global)"),
    }
}

fn repo_folder(bot: &Bot) -> Option<&Path> {
    bot.id.repo.as_ref()?;
    bot.path.ancestors().nth(FOLDERS_ABOVE_A_REPO_BOT)
}

fn starts(trigger: &BotTrigger) -> String {
    match trigger {
        BotTrigger::You => "starts when you ask it".to_string(),
        BotTrigger::Cron { when, .. } => format!("starts {when}"),
        BotTrigger::YourPullRequests { every_ms } => format!(
            "starts when one of your pull requests changes, checked {}",
            every(*every_ms)
        ),
        BotTrigger::Command { run, every_ms } => format!(
            "starts when the output of {} changes, checked {}",
            first_line(run),
            every(*every_ms)
        ),
        BotTrigger::Webhook { events } => {
            format!("starts when GitHub sends {}", events.join(" or "))
        }
    }
}

fn first_line(command: &str) -> &str {
    command.lines().next().unwrap_or_default()
}

fn every(ms: u64) -> String {
    let fits = UNITS
        .iter()
        .find(|(_, unit)| ms >= *unit && ms.is_multiple_of(*unit));
    match fits {
        Some((name, unit)) if ms == *unit => format!("every {name}"),
        Some((name, unit)) => format!("every {} {name}s", ms / unit),
        None => format!("every {} seconds", ms / 1000),
    }
}

fn to_review(repo: &BotsToReview) -> String {
    format!(
        "{} has {}. Trust the repo in tako to use them.",
        repo.folder.display(),
        count(repo.count, "bot")
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::agent::PermissionMode;
    use tako_protocol::bot::setup::{BotKnowledge, BotRules};
    use tako_protocol::bot::{BotFields, BotId, BotWebhook, CantCheck, Face};
    use tako_protocol::storage::{FileError, RepoId};

    use super::*;

    fn bot(repo: Option<&str>, trigger: BotTrigger, on: bool) -> Bot {
        Bot {
            id: BotId {
                repo: repo.map(|repo| RepoId(repo.to_string())),
                name: "pr-watcher".to_string(),
            },
            path: match repo {
                Some(_) => PathBuf::from("/home/example/api/.tako/bots/pr-watcher.md"),
                None => PathBuf::from("/home/example/.tako/bots/pr-watcher.md"),
            },
            content: BotContent::Fields(Box::new(BotFields {
                face: Face::Robot,
                trigger,
                mode: PermissionMode::Ask,
                reports: None,
                goal: "Watch my open PRs.".to_string(),
                repos: Vec::new(),
                loop_name: None,
                knowledge: BotKnowledge::default(),
                mcp: Vec::new(),
                permissions: BotRules::default(),
                reads_others: None,
                hash: String::new(),
            })),
            on,
            waits_in_line: false,
            newest: None,
            paused: None,
            cant_check: None,
            missing_server: None,
            webhook: None,
        }
    }

    #[test]
    fn a_bot_in_line_says_that_it_waits() {
        let mut waits = bot(None, BotTrigger::You, true);
        waits.waits_in_line = true;
        assert_eq!(
            line_of(&waits),
            "pr-watcher (global): waits for its turn, starts when you ask it"
        );
    }

    #[test]
    fn a_bot_that_cant_start_by_itself_says_why() {
        let mut stuck = bot(
            None,
            BotTrigger::YourPullRequests { every_ms: 60_000 },
            true,
        );
        stuck.cant_check = Some(CantCheck {
            why: "You aren't signed in.".to_string(),
            last: None,
        });
        assert_eq!(
            line_of(&stuck),
            "pr-watcher (global): can't check. You aren't signed in."
        );
        stuck.paused = Some("It started too often.".to_string());
        assert_eq!(
            line_of(&stuck),
            "pr-watcher (global): paused. It started too often."
        );
    }

    #[test]
    fn a_bot_says_what_its_webhook_needs() {
        let events = vec!["issues".to_string()];
        let mut triage = bot(None, BotTrigger::Webhook { events }, true);
        let mut webhook = BotWebhook {
            url: "http://127.0.0.1:47130/github/ab12".to_string(),
            secret: "bot-webhook-ab12".to_string(),
            has_secret: false,
            cant_listen: None,
            reached: None,
        };
        let mut says = |webhook: &BotWebhook| {
            triage.webhook = Some(webhook.clone());
            line_of(&triage)
        };
        assert_eq!(
            says(&webhook),
            "pr-watcher (global): needs a secret for its webhook. Run `tako bot webhook pr-watcher`."
        );
        webhook.has_secret = true;
        assert_eq!(
            says(&webhook),
            "pr-watcher (global): starts when GitHub sends issues"
        );
        webhook.cant_listen = Some("Port 47130 is in use.".to_string());
        assert_eq!(
            says(&webhook),
            "pr-watcher (global): can't listen. Port 47130 is in use."
        );
    }

    #[test]
    fn a_bot_says_where_it_lives_and_what_starts_it() {
        let cron = BotTrigger::Cron {
            cron: "0 9 * * 1".to_string(),
            when: "Mondays at 09:00".to_string(),
            next: None,
        };
        assert_eq!(
            line_of(&bot(None, cron, true)),
            "pr-watcher (global): starts Mondays at 09:00"
        );
        let api = Some("github.com/acme/api");
        assert_eq!(
            line_of(&bot(api, BotTrigger::You, false)),
            "pr-watcher in /home/example/api: off"
        );
    }

    #[test]
    fn each_trigger_has_its_words() {
        let run = "./status.sh\necho done".to_string();
        let events = vec!["issue_comment".to_string(), "check_run".to_string()];
        let cases = [
            (BotTrigger::You, "starts when you ask it"),
            (
                BotTrigger::YourPullRequests { every_ms: 60_000 },
                "starts when one of your pull requests changes, checked every minute",
            ),
            (
                BotTrigger::Command {
                    run,
                    every_ms: 300_000,
                },
                "starts when the output of ./status.sh changes, checked every 5 minutes",
            ),
            (
                BotTrigger::Webhook { events },
                "starts when GitHub sends issue_comment or check_run",
            ),
        ];
        for (trigger, says) in cases {
            assert_eq!(starts(&trigger), says);
        }
    }

    #[test]
    fn a_time_between_checks_uses_the_largest_unit_that_fits() {
        for (ms, says) in [
            (3_600_000, "every hour"),
            (7_200_000, "every 2 hours"),
            (5_400_000, "every 90 minutes"),
            (86_400_000, "every day"),
            (90_000, "every 90 seconds"),
        ] {
            assert_eq!(every(ms), says);
        }
    }

    #[test]
    fn a_broken_file_shows_its_line() {
        let mut broken = bot(None, BotTrigger::You, true);
        broken.content = BotContent::Error(FileError {
            path: broken.path.clone(),
            line: Some(3),
            column: None,
            message: "No loop is named careful.".to_string(),
        });
        assert_eq!(
            line_of(&broken),
            "pr-watcher (global): /home/example/.tako/bots/pr-watcher.md:3: error: No loop is named careful."
        );
    }
}
