use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::agent::PermissionMode;
use crate::arm::ArmId;
use crate::ask::FirstMessage;
use crate::client::{CallError, Client};
use crate::method;
use crate::mode::ArmMode;
use crate::model::{ArmModel, ModelSetting};
use crate::storage::RepoId;
use crate::task::Task;
use crate::types::SessionId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionGetParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub session: SessionId,
    pub folders: Vec<PathBuf>,
    pub repos: Vec<SessionRepo>,
    pub mode: PermissionMode,
    pub model: Option<ModelSetting>,
    pub arms: Vec<SessionArm>,
    pub first_message: Option<FirstMessage>,
    pub task: Option<Task>,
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
    pub worktree: PathBuf,
    pub branch: String,
    pub state: ArmState,
    pub mode: Option<ArmMode>,
    pub model: Option<ArmModel>,
    pub paused: Option<ArmPause>,
    pub in_turn: bool,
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
    Stopped,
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

impl Client {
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
