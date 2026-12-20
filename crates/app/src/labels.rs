use std::path::Path;

use agent_client_protocol_schema::v1::{ToolCallLocation, ToolCallStatus};
use tako_app::transcript::ToolContent;
use tako_protocol::arm::{ArmFailed, ArmId};
use tako_protocol::session::{ArmState, SessionArm};

pub const NEW_ARM: &str = "+ Arm";
pub const LOADING_SESSION: &str = "Loading the session…";
pub const LOADING_TRANSCRIPT: &str = "Loading the transcript…";
pub const NEW_ARM_PLACEHOLDER: &str = "What do you want to do?";
pub const CANCEL_HINT: &str = "Press Esc to cancel the turn.";
pub const NO_AGENT_READY: &str = "No agent is ready to start an arm.";
pub const THOUGHT: &str = "Thought";
pub const CANCEL: &str = "Cancel";
pub const SEND: &str = "Send";

pub fn chip_state(arm: &SessionArm, failure: Option<&ArmFailed>) -> String {
    if failure.is_some() {
        return "Failed".to_string();
    }
    match arm.state {
        ArmState::Stopped => "Stopped".to_string(),
        ArmState::Attached => format!("Open in {}'s CLI", arm.agent),
        ArmState::Running if arm.in_turn => "Working".to_string(),
        ArmState::Running => "Ready".to_string(),
    }
}

pub fn session_folders(names: &[String]) -> String {
    if names.is_empty() {
        "This session has no folders yet.".to_string()
    } else {
        format!("This session works in {}.", names.join(", "))
    }
}

pub fn composer_placeholder(arm: &ArmId) -> String {
    format!("Tell {arm} something…")
}

pub fn new_arm_note(agent: &str) -> String {
    format!("Starts a new {agent} arm")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Composer {
    Free,
    InTurn,
    Off(&'static str),
}

impl Composer {
    pub fn of(arm: &SessionArm) -> Composer {
        match arm.state {
            ArmState::Stopped => Composer::Off("This arm stopped. Pick + Arm to start a new one."),
            ArmState::Attached => Composer::Off("Exit the CLI to use this arm in tako."),
            ArmState::Running if arm.in_turn => Composer::InTurn,
            ArmState::Running => Composer::Free,
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Composer::Free => "",
            Composer::InTurn => CANCEL_HINT,
            Composer::Off(reason) => reason,
        }
    }

    pub fn takes_text(self) -> bool {
        !matches!(self, Composer::Off(_))
    }

    pub fn can_send(self) -> bool {
        self == Composer::Free
    }
}

pub fn history_failed(error: &str) -> String {
    format!("Can't load the transcript: {error}")
}

pub fn turn_ended(stop_reason: &str) -> String {
    match stop_reason {
        "end_turn" => "Done".to_string(),
        "cancelled" => "Canceled".to_string(),
        "max_tokens" => "Stopped: the reply hit the token limit".to_string(),
        "max_turn_requests" => "Stopped: the turn hit the request limit".to_string(),
        "refusal" => "The agent refused".to_string(),
        other => format!("Stopped: {other}"),
    }
}

pub fn tool_status(status: ToolCallStatus) -> &'static str {
    match status {
        ToolCallStatus::InProgress => "◐",
        ToolCallStatus::Completed => "✓",
        ToolCallStatus::Failed => "✕",
        _ => "○",
    }
}

pub fn tool_locations(locations: &[ToolCallLocation], worktree: &Path) -> String {
    locations
        .iter()
        .map(|location| match location.line {
            Some(line) => format!("{}:{line}", relative(&location.path, worktree)),
            None => relative(&location.path, worktree),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn tool_content(content: &ToolContent, worktree: &Path) -> String {
    match content {
        ToolContent::Text(text) => text.clone(),
        ToolContent::Diff {
            path,
            added,
            removed,
        } => format!("{} +{added} −{removed}", relative(path, worktree)),
        ToolContent::Terminal(terminal) => format!("Terminal {terminal}"),
    }
}

pub fn arm_failed(failure: &ArmFailed) -> String {
    let stderr = failure.stderr.trim();
    if stderr.is_empty() {
        failure.message.clone()
    } else {
        format!("{}\n{stderr}", failure.message)
    }
}

fn relative(path: &Path, worktree: &Path) -> String {
    path.strip_prefix(worktree)
        .unwrap_or(path)
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::storage::RepoId;

    use super::*;

    const WORKTREE: &str = "/Users/example/.tako/worktrees/api/claude-code-1";

    fn arm(state: ArmState, in_turn: bool) -> SessionArm {
        SessionArm {
            arm: ArmId("claude-code-1".to_string()),
            agent: "claude-code".to_string(),
            repo: RepoId("github.com/acme/api".to_string()),
            worktree: PathBuf::from(WORKTREE),
            branch: "tako/api/claude-code-1".to_string(),
            state,
            mode: None,
            model: None,
            paused: None,
            in_turn,
        }
    }

    fn failure(stderr: &str) -> ArmFailed {
        ArmFailed {
            arm: ArmId("claude-code-1".to_string()),
            code: -32603,
            message: "The agent quit.".to_string(),
            stderr: stderr.to_string(),
        }
    }

    #[test]
    fn the_chip_says_what_the_arm_is_doing() {
        assert_eq!(chip_state(&arm(ArmState::Running, true), None), "Working");
        assert_eq!(chip_state(&arm(ArmState::Running, false), None), "Ready");
        assert_eq!(chip_state(&arm(ArmState::Stopped, false), None), "Stopped");
        assert_eq!(
            chip_state(&arm(ArmState::Attached, false), None),
            "Open in claude-code's CLI"
        );
    }

    #[test]
    fn a_failure_wins_over_the_state() {
        let failed = failure("");
        assert_eq!(
            chip_state(&arm(ArmState::Running, true), Some(&failed)),
            "Failed"
        );
    }

    #[test]
    fn the_composer_sends_only_to_a_free_arm() {
        let free = Composer::of(&arm(ArmState::Running, false));
        let in_turn = Composer::of(&arm(ArmState::Running, true));
        let stopped = Composer::of(&arm(ArmState::Stopped, false));
        let attached = Composer::of(&arm(ArmState::Attached, false));
        assert!(free.can_send());
        assert!(!in_turn.can_send() && in_turn.takes_text());
        assert_eq!(in_turn.note(), CANCEL_HINT);
        assert!(!stopped.takes_text() && !attached.takes_text());
        assert_eq!(attached.note(), "Exit the CLI to use this arm in tako.");
    }

    #[test]
    fn each_stop_reason_has_its_own_text() {
        assert_eq!(turn_ended("end_turn"), "Done");
        assert_eq!(turn_ended("cancelled"), "Canceled");
        assert_eq!(turn_ended("from_the_future"), "Stopped: from_the_future");
    }

    #[test]
    fn locations_show_relative_to_the_worktree() {
        let worktree = PathBuf::from(WORKTREE);
        let locations = [
            ToolCallLocation::new(worktree.join("src/net.ts")).line(12),
            ToolCallLocation::new("/etc/hosts"),
        ];
        assert_eq!(
            tool_locations(&locations, &worktree),
            "src/net.ts:12, /etc/hosts"
        );
    }

    #[test]
    fn a_diff_shows_its_path_and_line_counts() {
        let diff = ToolContent::Diff {
            path: PathBuf::from(WORKTREE).join("src/sync/client.ts"),
            added: 9,
            removed: 2,
        };
        assert_eq!(
            tool_content(&diff, Path::new(WORKTREE)),
            "src/sync/client.ts +9 −2"
        );
    }

    #[test]
    fn a_failure_shows_the_message_then_the_last_stderr_lines() {
        assert_eq!(arm_failed(&failure("")), "The agent quit.");
        assert_eq!(
            arm_failed(&failure("node: not found\n")),
            "The agent quit.\nnode: not found"
        );
    }
}
