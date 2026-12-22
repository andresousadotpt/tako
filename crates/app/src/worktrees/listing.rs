use jiff::Timestamp;
use tako_protocol::storage::RepoId;
use tako_protocol::worktree::{FailedRead, GitFailedData};
use tako_protocol::{CallError, RpcError, code};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listing {
    Listed,
    Failed(CantList),
    TryingAgain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CantList {
    pub why: WhyNot,
    pub at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhyNot {
    GitFailed {
        repo: Option<RepoId>,
        output: String,
    },
    NoAnswer,
    Other(String),
}

impl CantList {
    pub fn from_read(failed: &FailedRead) -> CantList {
        CantList {
            why: WhyNot::of_git(failed.error.clone()),
            at: failed.at.parse().unwrap_or(Timestamp::UNIX_EPOCH),
        }
    }
}

impl WhyNot {
    fn of_git(failed: GitFailedData) -> WhyNot {
        let output = failed.output.trim().to_string();
        match failed.command {
            Some(_) => WhyNot::GitFailed {
                repo: failed.repo,
                output,
            },
            None => WhyNot::Other(output),
        }
    }

    pub fn of(error: &CallError) -> WhyNot {
        match error {
            CallError::TimedOut(_) => WhyNot::NoAnswer,
            CallError::Rpc(error) => {
                git_failed(error).unwrap_or_else(|| WhyNot::Other(error.message.clone()))
            }
            CallError::Closed | CallError::Io(_) | CallError::Json(_) => {
                WhyNot::Other(error.to_string())
            }
        }
    }

    pub fn repo(&self) -> Option<&RepoId> {
        match self {
            WhyNot::GitFailed { repo, .. } => repo.as_ref(),
            WhyNot::NoAnswer | WhyNot::Other(_) => None,
        }
    }
}

fn git_failed(error: &RpcError) -> Option<WhyNot> {
    let is_from_git = error.code == code::GIT_FAILED;
    let failed = is_from_git.then(|| error.data_as()).flatten()?;
    Some(WhyNot::of_git(failed))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn failed(command: Option<&str>) -> CallError {
        CallError::Rpc(RpcError::git_failed(GitFailedData {
            command: command.map(str::to_string),
            exit: Some(128),
            output: "fatal: unable to read tree 8f3c1a2e\n".to_string(),
            repo: Some(RepoId("github.com/acme/api".to_string())),
        }))
    }

    #[test]
    fn a_git_call_that_fails_gives_the_repo_and_what_git_says() {
        let why = WhyNot::of(&failed(Some("git diff")));
        let repo = RepoId("github.com/acme/api".to_string());
        assert_eq!(why.repo(), Some(&repo));
        assert_eq!(
            why,
            WhyNot::GitFailed {
                repo: Some(repo.clone()),
                output: "fatal: unable to read tree 8f3c1a2e".to_string(),
            }
        );
    }

    #[test]
    fn a_failure_outside_git_gives_only_its_text() {
        let text = "fatal: unable to read tree 8f3c1a2e".to_string();
        assert_eq!(WhyNot::of(&failed(None)), WhyNot::Other(text));
        let disk = CallError::Rpc(RpcError::new(code::INTERNAL_ERROR, "The disk is full."));
        assert_eq!(
            WhyNot::of(&disk),
            WhyNot::Other("The disk is full.".to_string())
        );
    }

    #[test]
    fn a_call_that_takes_too_long_got_no_answer() {
        let slow = CallError::TimedOut(Duration::from_secs(10));
        assert_eq!(WhyNot::of(&slow), WhyNot::NoAnswer);
    }
}
