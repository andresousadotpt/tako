use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::agent::PermissionMode;
use crate::arm::{ArmFailed, ArmId};
use crate::ask::FirstMessage;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::mode::ArmMode;
use crate::model::{ArmModel, ModelSetting};
use crate::pull_request::story::PullRequestToRead;
use crate::storage::RepoId;
use crate::task::Task;
use crate::trust::ArmConfig;
use crate::types::{Empty, SessionId, SessionTitle, TerminalId};
use crate::{code, method};

pub const DELETE_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionGetParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub session: SessionId,
    #[serde(default)]
    pub title: SessionTitle,
    pub folders: Vec<PathBuf>,
    pub repos: Vec<SessionRepo>,
    pub mode: PermissionMode,
    pub model: Option<ModelSetting>,
    pub arms: Vec<SessionArm>,
    pub first_message: Option<FirstMessage>,
    pub task: Option<Task>,
    #[serde(default)]
    pub pull_request: Option<PullRequestToRead>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRepo {
    pub repo: RepoId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionArm {
    pub arm: ArmId,
    pub agent: String,
    pub repo: RepoId,
    pub worktree: Option<PathBuf>,
    pub branch: Option<String>,
    pub state: ArmState,
    pub mode: Option<ArmMode>,
    pub model: Option<ArmModel>,
    pub paused: Option<ArmPause>,
    pub in_turn: bool,
    pub failure: Option<ArmFailed>,
    #[serde(default)]
    pub goes_on: bool,
    #[serde(default)]
    pub has_agent_session: bool,
    #[serde(default)]
    pub prompt_waits: bool,
    #[serde(default)]
    pub config: ArmConfig,
}

impl SessionArm {
    pub fn works_in(&self, folder: &Path) -> bool {
        self.worktree.as_deref() == Some(folder)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmPause {
    pub agent: String,
    pub until: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmState {
    Running,
    Attached,
    Failed,
    Stopped,
}

impl ArmState {
    pub fn is_live(self) -> bool {
        matches!(self, ArmState::Running | ArmState::Attached)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAddFolderParams {
    pub session: SessionId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAddFolderResult {
    pub repo: Option<RepoId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRenameParams {
    pub session: SessionId,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDeleteParams {
    pub session: SessionId,
    pub discard: Vec<ConfirmedWorktree>,
    pub delete_anyway: Vec<PathBuf>,
    pub end_terminals: Vec<TerminalId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmedWorktree {
    pub worktree: PathBuf,
    pub revision: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDeleteResult {
    pub kept_branches: Vec<KeptBranch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptBranch {
    pub repo: RepoId,
    pub branch: String,
    pub commits: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncommittedChangesData {
    pub worktrees: Vec<UncommittedWorktree>,
    pub gone: Vec<GoneRepo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoneRepo {
    pub repo: RepoId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncommittedWorktree {
    pub worktree: PathBuf,
    pub repo: RepoId,
    pub revision: u64,
    pub files: Vec<String>,
    pub more_files: u32,
    pub added: u32,
    pub removed: u32,
    pub ignored: Vec<String>,
    pub more_ignored: u32,
    pub submodules: Vec<SubmoduleCommits>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleCommits {
    pub path: String,
    pub commits: u32,
}

impl RpcError {
    pub fn uncommitted_changes(data: UncommittedChangesData) -> RpcError {
        let message = "Deleting this session would lose work.";
        RpcError::new(code::UNCOMMITTED_CHANGES, message).with_data(data)
    }
}

impl Client {
    pub fn rename_session(&self, session: &SessionId, title: &str) -> Result<Empty, CallError> {
        let params = SessionRenameParams {
            session: session.clone(),
            title: title.to_string(),
        };
        self.call_with(method::SESSION_RENAME, &params)
    }

    pub fn delete_session(
        &self,
        params: &SessionDeleteParams,
    ) -> Result<SessionDeleteResult, CallError> {
        self.call_with_within(DELETE_TIMEOUT, method::SESSION_DELETE, params)
    }

    pub fn get_session(&self, session: &SessionId) -> Result<SessionInfo, CallError> {
        let params = SessionGetParams {
            session: session.clone(),
        };
        self.call_with(method::SESSION_GET, &params)
    }

    pub fn add_folder(
        &self,
        session: &SessionId,
        folder: PathBuf,
    ) -> Result<SessionAddFolderResult, CallError> {
        let params = SessionAddFolderParams {
            session: session.clone(),
            folder,
        };
        self.call_with(method::SESSION_ADD_FOLDER, &params)
    }
}
