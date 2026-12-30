use std::path::Path;

use tako_crash::hide_home;
use tako_protocol::arm::ArmId;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::attach::ArmBusyData;
use tako_protocol::session::{ArmState, SessionArm};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::GitFailedData;
use tako_protocol::{CallError, RpcError, code};

use crate::labels;

use super::question::{RepoFolders, YOUR_FOLDERS_STAY};

pub const WORKING: &str = "working";
pub const OPEN_IN_ITS_CLI: &str = "open in its CLI";
const REMOVES_A_WORKTREE: &str = "git worktree remove";
const SOME_FILES_CAN_BE_GONE: &str =
    "Some of the session's files can be gone already. Try again deletes the rest.";

pub fn title(session: &str) -> String {
    format!("tako couldn't delete “{session}”")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub why: String,
    pub shown: Shown,
    pub after: String,
    repo: Option<RepoId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Output {
        command: Option<String>,
        output: String,
    },
    Arms(Vec<BusyArm>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusyArm {
    pub badge: String,
    pub name: String,
    pub state: &'static str,
}

impl Failure {
    pub fn of(
        error: &CallError,
        folders: &RepoFolders,
        arms: &[SessionArm],
        home: Option<&Path>,
    ) -> Failure {
        let CallError::Rpc(error) = error else {
            return no_answer(error);
        };
        let busy: Option<ArmBusyData> = has_code(error, code::ARM_BUSY);
        if let Some(busy) = busy {
            return arms_work(&busy, folders, arms);
        }
        match has_code::<GitFailedData>(error, code::GIT_FAILED) {
            Some(failed) => git_failed(failed, folders, home),
            None => stays(None, hide_home(&error.message, home), None),
        }
    }

    pub fn deleted_nothing(&self) -> bool {
        matches!(self.shown, Shown::Arms(_))
    }

    pub fn source(&self, session: &SessionId) -> ErrorSource {
        ErrorSource::Delete {
            session: session.clone(),
            repo: self.repo.clone(),
        }
    }

    pub fn to_ask_about(&self, at: String) -> ShownError {
        let output = match &self.shown {
            Shown::Output { command, output } => command
                .iter()
                .chain([output])
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
            Shown::Arms(arms) => arms
                .iter()
                .map(|arm| format!("{}: {}", arm.name, arm.state))
                .collect::<Vec<_>>()
                .join("\n"),
        };
        ShownError {
            message: self.why.clone(),
            output,
            at,
        }
    }
}

fn has_code<T: serde::de::DeserializeOwned>(error: &RpcError, code: i32) -> Option<T> {
    (error.code == code).then(|| error.data_as()).flatten()
}

fn no_answer(error: &CallError) -> Failure {
    Failure {
        why: "takod didn't answer, so tako can't tell if the session is deleted.".to_string(),
        shown: Shown::Output {
            command: None,
            output: error.to_string(),
        },
        after: files_can_be_gone(),
        repo: None,
    }
}

fn stays(why: Option<String>, output: String, command: Option<String>) -> Failure {
    let why = why.map_or_else(
        || "The session stays.".to_string(),
        |why| format!("{why}, so the session stays."),
    );
    Failure {
        why,
        shown: Shown::Output { command, output },
        after: files_can_be_gone(),
        repo: None,
    }
}

fn git_failed(failed: GitFailedData, folders: &RepoFolders, home: Option<&Path>) -> Failure {
    let command = failed.command.as_deref().map(without_options);
    let why = failed.repo.as_ref().map(|repo| {
        let name = folders.name(repo);
        match command.as_deref() {
            Some(REMOVES_A_WORKTREE) => format!("git couldn't remove {name}'s worktree"),
            Some(_) => format!("git failed in {name}'s worktree"),
            None => format!("tako couldn't delete {name}'s worktree"),
        }
    });
    Failure {
        repo: failed.repo,
        ..stays(why, hide_home(&failed.output, home), command)
    }
}

fn without_options(command: &str) -> String {
    command
        .split(' ')
        .take_while(|word| !word.starts_with('-'))
        .collect::<Vec<_>>()
        .join(" ")
}

fn files_can_be_gone() -> String {
    format!("{SOME_FILES_CAN_BE_GONE} {YOUR_FOLDERS_STAY}")
}

fn arms_work(busy: &ArmBusyData, folders: &RepoFolders, arms: &[SessionArm]) -> Failure {
    let named = named_arm(busy, folders, arms);
    let others = arms
        .iter()
        .filter(|arm| arm.arm != busy.arm)
        .filter_map(|arm| Some(busy_arm(&arm.arm, &arm.repo, folders, state_of(arm)?)));
    let shown: Vec<BusyArm> = [named].into_iter().chain(others).collect();
    let (why, after) = why_arms_stop_it(&shown);
    Failure {
        why: format!("{why}, so the session stays. Nothing is deleted."),
        shown: Shown::Arms(shown),
        after: format!("{after} Then try again."),
        repo: None,
    }
}

fn named_arm(busy: &ArmBusyData, folders: &RepoFolders, arms: &[SessionArm]) -> BusyArm {
    let state = if busy.attached {
        OPEN_IN_ITS_CLI
    } else {
        WORKING
    };
    let repo = arms.iter().find(|arm| arm.arm == busy.arm);
    let repo = repo.map_or_else(|| RepoId(busy.arm.0.clone()), |arm| arm.repo.clone());
    busy_arm(&busy.arm, &repo, folders, state)
}

fn busy_arm(arm: &ArmId, repo: &RepoId, folders: &RepoFolders, state: &'static str) -> BusyArm {
    BusyArm {
        badge: folders.badge(repo),
        name: arm.0.clone(),
        state,
    }
}

fn state_of(arm: &SessionArm) -> Option<&'static str> {
    if arm.state == ArmState::Attached {
        Some(OPEN_IN_ITS_CLI)
    } else {
        arm.in_turn.then_some(WORKING)
    }
}

fn why_arms_stop_it(arms: &[BusyArm]) -> (String, &'static str) {
    let working: Vec<&str> = names_in(arms, WORKING);
    match working.as_slice() {
        [] => {
            let attached = names_in(arms, OPEN_IN_ITS_CLI);
            let is = if attached.len() == 1 { "is" } else { "are" };
            let why = format!("{} {is} open in the CLI", labels::listed(&attached));
            (why, "Exit the CLI first.")
        }
        [one] => (
            format!("{one} started to work"),
            "Wait until it's done, or stop it.",
        ),
        several => (
            format!("{} started to work", labels::listed(several)),
            "Wait until they're done, or stop them.",
        ),
    }
}

fn names_in<'a>(arms: &'a [BusyArm], state: &str) -> Vec<&'a str> {
    arms.iter()
        .filter(|arm| arm.state == state)
        .map(|arm| arm.name.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::session::{DELETE_TIMEOUT, SessionInfo};
    use tako_protocol::trust::ArmConfig;

    use super::*;

    fn repo() -> RepoId {
        RepoId("github.com/acme/sync-service".to_string())
    }

    fn arm(name: &str, state: ArmState, in_turn: bool) -> SessionArm {
        SessionArm {
            arm: ArmId(name.to_string()),
            agent: "codex".to_string(),
            repo: repo(),
            worktree: Some(PathBuf::from("/worktrees").join(name)),
            branch: Some(format!("tako/api/{name}")),
            your_folder: None,
            state,
            mode: None,
            model: None,
            paused: None,
            in_turn,
            waits_for: None,
            waits_for_fetch: false,
            failure: None,
            goes_on: false,
            has_agent_session: true,
            prompt_waits: false,
            config: ArmConfig::On,
            usage: None,
        }
    }

    fn failure(error: RpcError, arms: &[SessionArm]) -> Failure {
        let home = Path::new("/Users/example");
        let folders = RepoFolders::default();
        Failure::of(&CallError::Rpc(error), &folders, arms, Some(home))
    }

    fn git(command: Option<&str>, output: &str) -> Failure {
        let data = GitFailedData {
            command: command.map(str::to_string),
            exit: Some(255),
            output: output.to_string(),
            repo: Some(repo()),
        };
        failure(RpcError::git_failed(data), &[])
    }

    fn busy(name: &str, attached: bool) -> RpcError {
        RpcError::arm_busy(ArmBusyData {
            arm: ArmId(name.to_string()),
            attached,
        })
    }

    #[test]
    fn a_worktree_git_cant_remove_names_the_repo_and_the_command() {
        let failure = git(
            Some("git worktree remove --force --force /Users/example/.tako/worktrees/a"),
            "error: failed to delete '/Users/example/.tako/worktrees/a': Directory not empty",
        );
        assert_eq!(
            failure.why,
            "git couldn't remove sync-service's worktree, so the session stays."
        );
        let shown = Shown::Output {
            command: Some("git worktree remove".to_string()),
            output: "error: failed to delete '~/.tako/worktrees/a': Directory not empty"
                .to_string(),
        };
        assert_eq!(failure.shown, shown);
        let source = failure.source(&SessionId("api".to_string()));
        assert!(
            matches!(source, ErrorSource::Delete { repo: Some(failed), .. } if failed == repo())
        );
    }

    #[test]
    fn another_git_call_or_none_isnt_called_a_removal() {
        assert_eq!(
            git(Some("git rev-list --all"), "fatal: bad object").why,
            "git failed in sync-service's worktree, so the session stays."
        );
        let files = git(None, "Can't delete /tmp/a: Permission denied");
        assert_eq!(
            files.why,
            "tako couldn't delete sync-service's worktree, so the session stays."
        );
        assert!(matches!(files.shown, Shown::Output { command: None, .. }));
    }

    #[test]
    fn an_error_with_no_details_shows_its_message() {
        let failure = failure(RpcError::internal("Can't delete the session's files."), &[]);
        assert_eq!(failure.why, "The session stays.");
        assert_eq!(
            failure.to_ask_about(String::new()).output,
            "Can't delete the session's files."
        );
    }

    #[test]
    fn with_no_answer_it_doesnt_say_the_session_stays() {
        let folders = RepoFolders::default();
        let failure = Failure::of(&CallError::TimedOut(DELETE_TIMEOUT), &folders, &[], None);
        assert!(
            failure
                .why
                .ends_with("can't tell if the session is deleted.")
        );
    }

    #[test]
    fn an_arm_that_works_is_listed_with_its_repo() {
        let arms = [
            arm("writer", ArmState::Running, false),
            arm("reader", ArmState::Running, false),
        ];
        let failure = failure(busy("writer", false), &arms);
        assert_eq!(
            failure.why,
            "writer started to work, so the session stays. Nothing is deleted."
        );
        assert_eq!(
            failure.after,
            "Wait until it's done, or stop it. Then try again."
        );
        let listed = BusyArm {
            badge: repo().0,
            name: "writer".to_string(),
            state: WORKING,
        };
        assert_eq!(failure.shown, Shown::Arms(vec![listed]));
    }

    #[test]
    fn every_arm_that_works_is_listed() {
        let arms = [
            arm("writer", ArmState::Running, true),
            arm("reader", ArmState::Running, true),
            arm("tester", ArmState::Attached, false),
        ];
        let failure = failure(busy("writer", false), &arms);
        assert!(failure.why.starts_with("writer and reader started to work"));
        assert_eq!(
            failure.after,
            "Wait until they're done, or stop them. Then try again."
        );
        assert_eq!(
            failure.to_ask_about(String::new()).output,
            "writer: working\nreader: working\ntester: open in its CLI"
        );
    }

    #[test]
    fn an_arm_in_its_cli_says_to_exit_it() {
        let failure = failure(busy("writer", true), &[]);
        assert_eq!(
            failure.why,
            "writer is open in the CLI, so the session stays. Nothing is deleted."
        );
        assert_eq!(failure.after, "Exit the CLI first. Then try again.");
    }

    #[test]
    fn the_folders_of_the_session_name_the_repo() {
        let info: SessionInfo = serde_json::from_value(serde_json::json!({
            "session": "api",
            "folders": ["/code/sync"],
            "repos": [{"repo": repo(), "folder": "/code/sync"}],
            "mode": "ask",
            "model": null,
            "arms": [],
        }))
        .unwrap();
        let data = GitFailedData {
            command: None,
            exit: None,
            output: String::new(),
            repo: Some(repo()),
        };
        let error = CallError::Rpc(RpcError::git_failed(data));
        let failure = Failure::of(&error, &RepoFolders::of(&info), &[], None);
        assert!(
            failure
                .why
                .starts_with("tako couldn't delete sync's worktree")
        );
    }
}
