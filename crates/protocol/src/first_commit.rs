use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::storage::RepoId;
use crate::types::SessionId;
use crate::{code, method};

pub const FIRST_COMMIT_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstCommitParams {
    pub session: SessionId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstCommit {
    pub has_git: bool,
    pub rows: Vec<FirstCommitRow>,
    pub revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstCommitRow {
    pub path: String,
    pub files: u32,
    pub bytes: u64,
    pub why_not: Option<WhyNotCommitted>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyNotCommitted {
    OftenHoldsSecrets,
    TooLarge,
    RepoOfItsOwn,
    CantRead,
    MadeByTools,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoMakeParams {
    pub session: SessionId,
    pub folder: PathBuf,
    pub leave_out: Vec<String>,
    pub revision: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoMakeResult {
    pub repo: RepoId,
}

impl WhyNotCommitted {
    pub fn is_up_to_you(self) -> bool {
        matches!(
            self,
            WhyNotCommitted::OftenHoldsSecrets | WhyNotCommitted::TooLarge
        )
    }
}

impl FirstCommitRow {
    pub fn is_up_to_you(&self) -> bool {
        self.why_not.is_none_or(WhyNotCommitted::is_up_to_you)
    }
}

impl RpcError {
    pub fn first_commit_changed(folder: &str) -> RpcError {
        let message = format!("Something in {folder} changed, so look at the files again.");
        RpcError::new(code::FIRST_COMMIT_CHANGED, message)
    }

    pub fn a_repo_is_made() -> RpcError {
        let message = "tako makes a git repo of this folder. Try again when it's done.";
        RpcError::new(code::ARM_BUSY, message)
    }

    pub fn system_protection_is_off_for_a_new_repo() -> RpcError {
        let message = "Make it a repo needs System Integrity Protection, and it's off on this Mac. Without it, tako can't tell its own app from another program. Turn it on in macOS Recovery.";
        RpcError::new(code::ONLY_THE_APP, message)
    }
}

impl Client {
    pub fn first_commit(&self, params: &FirstCommitParams) -> Result<FirstCommit, CallError> {
        self.call_with_within(FIRST_COMMIT_TIMEOUT, method::REPO_FIRST_COMMIT, params)
    }

    pub fn make_a_repo(&self, params: &RepoMakeParams) -> Result<RepoMakeResult, CallError> {
        self.call_as_app_within(FIRST_COMMIT_TIMEOUT, method::REPO_MAKE, params)
    }
}
