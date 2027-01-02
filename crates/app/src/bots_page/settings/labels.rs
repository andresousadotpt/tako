use std::path::Path;

use tako_protocol::agent::PermissionMode;
use tako_protocol::bot::{BotId, BotTrigger, Face, Reports};
use tako_terminal::visible;

use crate::bots_page::labels::{every, first_line, what_starts_it};
use crate::bots_page::trigger::events::names_on_github;

pub const PERMISSION_MODE: &str = "Permission mode";
pub const STRANGERS_CAN_WRITE: &str =
    "Strangers can write in issues, PRs, and email. So these two are off for it.";
const OFF_FOR_IT: &str = "Off: this bot reads text from strangers.";

pub const RULES: &str = "Rules";
pub const RULES_ADD_UP: &str = "They add to your own rules and the ones of the repo. Deny wins.";
pub const YOUR_OTHER_RULES: &str = "Your other rules";
pub const REMOVE_THE_RULE: &str = "Remove the rule";

pub const PLUS_RULE: &str = "+ Rule";
pub const A_RULE_STARTS_WITH: &str = "Start with run, edit, read, fetch, or mcp.";
pub const CANT_READ_THE_RULE: &str = "tako can't read this. Write it like run(npm test *).";
pub const ADD: &str = "Add";

pub const EDIT: &str = "Edit";
pub const CHANGE: &str = "Change";
pub const SAVE: &str = "Save";
pub const ITS_NEXT_RUN: &str = "Its next run uses the new goal.";

pub const LOOP: &str = "Loop";
pub const WHAT_A_LOOP_IS_FOR: &str = "For big parts of its work. It works alone otherwise.";
pub const NO_LOOP: &str = "None";
pub const TELL_ME: &str = "Tell me when it's done";
pub const ALWAYS_WHEN_STUCK: &str = "When it's stuck, tako always tells you.";
pub const FACE: &str = "Face";
pub const PICK_A_FACE: &str = "Pick a face";
pub const FILE: &str = "File";
pub const SHOW_THE_STEPS: &str = "Show the steps";

pub const WHAT_IT_CAN_READ: &str = "What it can read";
pub const BESIDES_THE_REPO: &str = "Besides the repo it works in.";
pub const BESIDES_ITS_FOLDER: &str = "Besides its own folder.";
pub const LIBRARY: &str = "Knowledge library";
pub const NOTES: &str = "Your notes";
pub const PLUS_FILES: &str = "+ Files";
pub const PICK_THE_FILES: &str = "Let it read";
pub const STOP_READING_IT: &str = "Stop reading it";

pub const MCP_SERVERS: &str = "MCP servers";
pub const ONLY_THE_ONES_YOU_PICK: &str = "It reaches only the ones you pick here.";
pub const YOU_HAVE_NO_SERVERS: &str = "You have no MCP servers yet.";
pub const STRANGERS_TITLE: &str = "A bot with an MCP server can read text from strangers";
pub const ADD_RULES_INSTEAD: &str =
    "So it can't use Auto review or Full access. Add rules instead.";

pub fn what_starts(bot: &BotId) -> String {
    format!("What starts {}", visible(&bot.name))
}

pub const fn what_a_mode_does(mode: PermissionMode, is_off: bool) -> &'static str {
    match mode {
        PermissionMode::ReadOnly => "It reads and searches. It changes nothing.",
        PermissionMode::Ask => "tako blocks what no rule allows, and its report lists it.",
        PermissionMode::AcceptEdits => "It edits files in its worktree without a rule.",
        PermissionMode::AutoReview | PermissionMode::FullAccess if is_off => OFF_FOR_IT,
        PermissionMode::AutoReview => "The agent's own AI reviewer approves each action.",
        PermissionMode::FullAccess => "It does anything without asking, in its sandbox.",
    }
}

pub const fn report(reports: Option<Reports>) -> &'static str {
    match reports {
        None => "As in Settings",
        Some(Reports::Notification) => "Notification",
        Some(Reports::Tako) => "Only in tako",
    }
}

pub const fn face(face: &Face) -> &'static str {
    match face {
        Face::Robot => "Robot",
        Face::Cat => "Cat",
        Face::Ghost => "Ghost",
        Face::Frog => "Frog",
        Face::Initials => "Its initials",
        Face::Image(_) => "Your picture",
    }
}

pub fn what_starts_it_and_when(trigger: &BotTrigger, repo: Option<&str>) -> String {
    let starts = what_starts_it(trigger, repo);
    match trigger {
        BotTrigger::You => "You chat with it".to_string(),
        BotTrigger::Cron { .. } => starts,
        BotTrigger::YourPullRequests { every_ms } => format!("{starts}, {}", every(*every_ms)),
        BotTrigger::Command { run, every_ms } => {
            let (run, every) = (first_line(run), every(*every_ms));
            format!("When {run} prints something new, {every}")
        }
        BotTrigger::Webhook { events } => format!("GitHub: {}", names_on_github(events)),
    }
}

pub fn not_in_the_repo(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    format!("{} isn't in the bot's repo.", visible(&name))
}

pub fn change_the_mode_first(mode: PermissionMode) -> String {
    format!(
        "It's in {}. Pick another permission mode first: a server can bring text from strangers.",
        mode.name()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_starts_a_bot_reads_as_one_line() {
        let says = |trigger: BotTrigger| what_starts_it_and_when(&trigger, Some("sync-service"));
        assert_eq!(
            says(BotTrigger::YourPullRequests { every_ms: 60_000 }),
            "Your PRs in sync-service, every minute"
        );
        assert_eq!(
            says(BotTrigger::Command {
                run: "./status.sh".to_string(),
                every_ms: 300_000
            }),
            "When ./status.sh prints something new, every 5 minutes"
        );
        assert_eq!(
            says(BotTrigger::Webhook {
                events: vec!["issues".to_string()]
            }),
            "GitHub: Issues"
        );
        assert_eq!(says(BotTrigger::You), "You chat with it");
    }
}
