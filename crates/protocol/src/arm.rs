use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::AgentState;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::learning_session::Learn;
use crate::model::ModelSetting;
use crate::storage::RepoId;
use crate::types::{Empty, SessionId};
use crate::{code, method};

pub const QUEUED: &str = "queued";
pub const WORKTREE: &str = "worktree";
pub const NEW_AGENT_SESSION: &str = "_tako/new_agent_session";
pub const NEW_WORKTREE: &str = "_tako/new_worktree";
pub const WRITES_IN_YOUR_FOLDER: &str = "_tako/writes_in_your_folder";
pub const FOLDER_ADDED: &str = "_tako/folder_added";
pub const SAVED_AS_A_FOLDER: &str = "_tako/saved_as_a_folder";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWorktreeUpdate {
    pub repo: RepoId,
    pub base: String,
    pub is_newest: bool,
    pub had_a_pull_request: bool,
}

impl NewWorktreeUpdate {
    pub fn to_update(&self) -> Value {
        json!({
            "sessionUpdate": NEW_WORKTREE,
            "repo": self.repo,
            "base": self.base,
            "is_newest": self.is_newest,
            "had_a_pull_request": self.had_a_pull_request,
        })
    }

    pub fn of(update: &Value) -> Option<NewWorktreeUpdate> {
        (update["sessionUpdate"] == NEW_WORKTREE)
            .then(|| NewWorktreeUpdate::deserialize(update).ok())
            .flatten()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritesInYourFolderUpdate {
    pub arm: ArmId,
    pub folder: PathBuf,
}

impl WritesInYourFolderUpdate {
    pub fn to_update(&self) -> Value {
        json!({
            "sessionUpdate": WRITES_IN_YOUR_FOLDER,
            "arm": self.arm,
            "folder": self.folder,
        })
    }

    pub fn of(update: &Value) -> Option<WritesInYourFolderUpdate> {
        (update["sessionUpdate"] == WRITES_IN_YOUR_FOLDER)
            .then(|| WritesInYourFolderUpdate::deserialize(update).ok())
            .flatten()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderAddedUpdate {
    pub folder: PathBuf,
}

impl FolderAddedUpdate {
    pub fn to_update(&self) -> Value {
        json!({
            "sessionUpdate": FOLDER_ADDED,
            "folder": self.folder,
        })
    }

    pub fn of(update: &Value) -> Option<FolderAddedUpdate> {
        (update["sessionUpdate"] == FOLDER_ADDED)
            .then(|| FolderAddedUpdate::deserialize(update).ok())
            .flatten()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAsAFolderUpdate {
    pub folder: PathBuf,
}

impl SavedAsAFolderUpdate {
    pub fn to_update(&self) -> Value {
        json!({
            "sessionUpdate": SAVED_AS_A_FOLDER,
            "folder": self.folder,
        })
    }

    pub fn of(update: &Value) -> Option<SavedAsAFolderUpdate> {
        (update["sessionUpdate"] == SAVED_AS_A_FOLDER)
            .then(|| SavedAsAFolderUpdate::deserialize(update).ok())
            .flatten()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ArmId(pub String);

impl fmt::Display for ArmId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmStartParams {
    pub session: SessionId,
    pub repo: Option<RepoId>,
    pub agent: String,
    pub prompt: String,
    pub worktree_of: Option<ArmId>,
    pub model: Option<ModelSetting>,
    pub arm_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_file: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learn: Option<Learn>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmStartResult {
    pub arm: ArmId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmPromptParams {
    pub arm: ArmId,
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmParams {
    pub arm: ArmId,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ArmHistoryResult {
    pub updates: Vec<Value>,
    #[serde(default)]
    pub lost: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStopParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStopResult {
    pub arms: Vec<ArmId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmStarted {
    pub arm: ArmId,
    pub session: SessionId,
    pub agent: String,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArmUpdate {
    pub arm: ArmId,
    pub update: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmTurnEnded {
    pub arm: ArmId,
    pub stop_reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmFailed {
    pub arm: ArmId,
    pub code: i32,
    pub message: String,
    pub stderr: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmWaits {
    pub arm: ArmId,
    pub waits_for: Option<ArmId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmPaused {
    pub arm: ArmId,
    pub agent: String,
    pub until: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentNotReadyData {
    pub agent: String,
    pub state: AgentState,
    pub reason: String,
}

impl RpcError {
    pub fn agent_not_ready(data: AgentNotReadyData) -> RpcError {
        RpcError::new(code::AGENT_NOT_READY, data.reason.clone()).with_data(data)
    }
}

impl Client {
    pub fn start_arm(&self, params: &ArmStartParams) -> Result<ArmStartResult, CallError> {
        self.call_with(method::ARM_START, params)
    }

    pub fn prompt_arm(&self, arm: &ArmId, prompt: &str) -> Result<Empty, CallError> {
        let params = ArmPromptParams {
            arm: arm.clone(),
            prompt: prompt.to_string(),
        };
        self.call_with(method::ARM_PROMPT, &params)
    }

    pub fn cancel_arm(&self, arm: &ArmId) -> Result<Empty, CallError> {
        self.call_with(method::ARM_CANCEL, &arm_params(arm))
    }

    pub fn stop_arm(&self, arm: &ArmId) -> Result<Empty, CallError> {
        self.call_with(method::ARM_STOP, &arm_params(arm))
    }

    pub fn start_arm_again(&self, arm: &ArmId) -> Result<Empty, CallError> {
        self.call_with(method::ARM_START_AGAIN, &arm_params(arm))
    }

    pub fn arm_history(&self, arm: &ArmId) -> Result<ArmHistoryResult, CallError> {
        self.call_with(method::ARM_HISTORY, &arm_params(arm))
    }

    pub fn stop_session(&self, session: &SessionId) -> Result<SessionStopResult, CallError> {
        let params = SessionStopParams {
            session: session.clone(),
        };
        self.call_with(method::SESSION_STOP, &params)
    }
}

fn arm_params(arm: &ArmId) -> ArmParams {
    ArmParams { arm: arm.clone() }
}
