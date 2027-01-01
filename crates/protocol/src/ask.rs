use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::method;
use crate::schedule::{RunId, ScheduleId};
use crate::storage::RepoId;
use crate::types::SessionId;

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
    Index,
    BusinessKnowledge {
        session: SessionId,
        repo: RepoId,
    },
    Learner,
    BrainMap {
        repo: Option<RepoId>,
    },
    RepoSettings,
    Schedule {
        schedule: ScheduleId,
        run: RunId,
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
            ErrorSource::Index => "index",
            ErrorSource::BusinessKnowledge { .. } => "business_knowledge",
            ErrorSource::Learner => "learner",
            ErrorSource::BrainMap { .. } => "brain_map",
            ErrorSource::RepoSettings => "repo_settings",
            ErrorSource::Schedule { .. } => "schedule",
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

impl Client {
    pub fn ask_about_error(&self, params: &ErrorAskParams) -> Result<ErrorAskResult, CallError> {
        self.call_with(method::ERROR_ASK, params)
    }
}
