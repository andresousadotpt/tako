use std::path::Path;

use tako_protocol::arm::ArmId;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::types::SessionId;

use crate::sessions::folder_name;

pub const OPEN_IN_TERMINAL: &str = "Open in terminal";
pub const START_AN_ARM_FIRST: &str = "Start an arm first";
pub const TITLE: &str = "Open an arm in a terminal";
pub const INTRO: &str =
    "The agent's own CLI, with the same history and worktree. Exit the CLI to come back to tako.";
pub const COPY: &str = "Copy";
pub const COPIED: &str = "Copied";
pub const OPENING: &str = "Opening…";
pub const REVIEW: &str = "Review";
pub const SHOW_THE_TERMINAL: &str = "Show the terminal";
pub const IN_ITS_CLI: &str = "in its CLI";

pub const WORKS_NOW: &str = "Works now";
pub const HAS_NO_CLI: &str = "Its agent has no CLI";
pub const IN_ANOTHER_TERMINAL: &str = "In another terminal";
pub const IN_THE_TERMINAL_TAB: &str = "In the Terminal tab";
pub const NOT_TRUSTED: &str = "Not trusted";
pub const NOT_PROMPTED_YET: &str = "Not prompted yet";
pub const A_PROMPT_WAITS: &str = "A prompt waits";
pub const NOT_ON_YOUR_PATH: &str = "Not on your PATH";

pub const AGENT_HAS_NO_CLI: &str = "This agent can't open in a terminal. It has no CLI.";
pub const PROTECTION_IS_OFF: &str = "Terminals need System Integrity Protection, and it's off on this Mac. Copy the command and run it in another app.";

const COMES_BACK: &str = "When the CLI exits, the arm comes back to tako.";

pub fn open_in_the_terminal_tab(agent: &str) -> String {
    format!("Open in {agent}'s CLI. {COMES_BACK}")
}

pub fn open_in_a_terminal_outside_tako(agent: &str) -> String {
    format!("Open in {agent}'s CLI, in another terminal. {COMES_BACK}")
}

pub fn attach_command(session: &SessionId, arm: &ArmId) -> String {
    format!("tako attach {session} {arm}")
}

pub fn own_rules(agent: &str) -> String {
    format!(
        "tako's permission rules don't apply in the CLI. {agent} uses its own. The CLI doesn't get tako's MCP server."
    )
}

pub fn works_now(arm: &ArmId) -> String {
    format!("{arm} works now. Open it when the turn ends, or cancel the turn first.")
}

pub fn open_in_another_terminal(arm: &ArmId) -> String {
    format!("tako attach opened {arm} in another terminal. Exit the CLI there first.")
}

pub fn isnt_trusted(folder: &Path, own: RepoOrFolder) -> String {
    let (name, own) = (folder_name(folder), own.word());
    format!(
        "{name} isn't trusted in tako. Its files can run commands in the CLI, so review the {own} first."
    )
}

pub fn worktree_isnt_trusted(arm: &ArmId) -> String {
    format!(
        "The config in {arm}'s worktree isn't what you trusted. It can run commands in the CLI, so review it first."
    )
}

pub fn has_no_agent_session(arm: &ArmId) -> String {
    format!("{arm} has no agent session yet. Prompt it in tako first.")
}

pub fn a_prompt_waits_for(arm: &ArmId) -> String {
    format!("A prompt waits for {arm}. Open it after tako sends the prompt.")
}

pub fn isnt_on_your_path(command: &str, agent: &str) -> String {
    format!("{command} isn't on your PATH. Install {agent}, or add {command} to your PATH.")
}

pub fn too_many_terminals(limit: usize) -> String {
    format!(
        "{limit} terminals are open, the most tako can run. Close one first, or copy the command and run it in another app."
    )
}

pub fn cant_open_a_terminal(reason: &str, arm: &ArmId) -> String {
    format!("Can't open a terminal: {reason}. {arm} is back in tako.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_names_the_session_and_the_arm() {
        let (session, arm) = (
            SessionId("add-retry".to_string()),
            ArmId("writer".to_string()),
        );
        assert_eq!(
            attach_command(&session, &arm),
            "tako attach add-retry writer"
        );
    }

    #[test]
    fn a_repo_or_a_folder_you_havent_trusted_goes_by_its_folder_name() {
        let shown = |own| isnt_trusted(Path::new("/Users/example/repos/sync-service"), own);
        assert_eq!(
            shown(RepoOrFolder::Repo),
            "sync-service isn't trusted in tako. Its files can run commands in the CLI, so review the repo first."
        );
        assert_eq!(
            shown(RepoOrFolder::Folder),
            "sync-service isn't trusted in tako. Its files can run commands in the CLI, so review the folder first."
        );
    }
}
