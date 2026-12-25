use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::storage::RepoId;
use crate::types::SessionId;
use crate::{code, method};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ErrorSource {
    Arm {
        arm: ArmId,
    },
    File {
        path: PathBuf,
    },
    Worktree {
        session: SessionId,
        worktree: PathBuf,
        path: Option<String>,
    },
    Changes {
        session: SessionId,
        repo: Option<RepoId>,
    },
    Delete {
        session: SessionId,
        repo: Option<RepoId>,
    },
    Terminal {
        session: SessionId,
        folder: PathBuf,
    },
    Push {
        session: SessionId,
        worktree: PathBuf,
    },
    PullRequest {
        session: SessionId,
    },
}

impl ErrorSource {
    pub fn kind(&self) -> &'static str {
        match self {
            ErrorSource::Arm { .. } => "arm",
            ErrorSource::File { .. } => "file",
            ErrorSource::Worktree { .. } => "worktree",
            ErrorSource::Changes { .. } => "changes",
            ErrorSource::Delete { .. } => "delete",
            ErrorSource::Terminal { .. } => "terminal",
            ErrorSource::Push { .. } => "push",
            ErrorSource::PullRequest { .. } => "pull_request",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownError {
    pub message: String,
    pub output: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorAskParams {
    pub source: ErrorSource,
    pub shown: ShownError,
    pub folder: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorAskResult {
    pub session: SessionId,
    pub shown: bool,
    pub removed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstMessage {
    pub text: String,
    pub removed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoFolderData {
    pub kind: String,
}

impl RpcError {
    pub fn no_folder(source: &ErrorSource) -> RpcError {
        RpcError::new(
            code::NO_FOLDER,
            "This error has no folder with a repo. Pick a folder.",
        )
        .with_data(NoFolderData {
            kind: source.kind().to_string(),
        })
    }
}

impl Client {
    pub fn ask_about_error(&self, params: &ErrorAskParams) -> Result<ErrorAskResult, CallError> {
        self.call_with(method::ERROR_ASK, params)
    }
}
