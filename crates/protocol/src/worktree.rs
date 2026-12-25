use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::storage::RepoId;
use crate::types::SessionId;
use crate::{code, method};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeWatchParams {
    pub session: Option<SessionId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeWatchResult {
    pub worktrees: Vec<Worktree>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worktree {
    pub worktree: PathBuf,
    pub session: SessionId,
    pub repo: RepoId,
    pub arms: Vec<ArmId>,
    pub branch: Option<String>,
    pub since: Option<Since>,
    pub base: String,
    pub head: String,
    pub files: Vec<ChangedFile>,
    pub more_files: u32,
    #[serde(default)]
    pub left_out: Vec<LeftOut>,
    #[serde(default)]
    pub more_left_out: u32,
    #[serde(default)]
    pub can_redo: bool,
    #[serde(default)]
    pub can_be_a_repo: bool,
    pub revision: u64,
    pub watching: Watching,
    pub read_at: String,
    pub failed: Option<FailedRead>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Since {
    pub arm: ArmId,
    pub at: String,
    pub started_again: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    pub path: String,
    #[serde(flatten)]
    pub why: WhyLeftOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum WhyLeftOut {
    TooLarge { bytes: u64 },
    OftenHoldsSecrets,
    RepoOfItsOwn,
    CantRead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedRead {
    pub at: String,
    pub error: GitFailedData,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub added: u32,
    pub removed: u32,
    pub uncommitted: bool,
    pub revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Conflicted,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Watching {
    #[default]
    Events,
    Polling,
    Gone,
    Merged,
    PullRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitFailedData {
    pub command: Option<String>,
    pub exit: Option<i32>,
    pub output: String,
    pub repo: Option<RepoId>,
}

impl RpcError {
    pub fn git_failed(data: GitFailedData) -> RpcError {
        let message = match &data.command {
            Some(_) => format!("git failed: {}", data.output),
            None => data.output.clone(),
        };
        RpcError::new(code::GIT_FAILED, message).with_data(data)
    }
}

impl Client {
    pub fn watch_worktrees(
        &self,
        session: Option<&SessionId>,
    ) -> Result<WorktreeWatchResult, CallError> {
        let params = WorktreeWatchParams {
            session: session.cloned(),
        };
        self.call_with(method::WORKTREE_WATCH, &params)
    }
}
