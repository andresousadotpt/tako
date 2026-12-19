use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::storage::RepoId;
use crate::types::Empty;
use crate::{code, method};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustState {
    None,
    Untrusted,
    Trusted,
    Changed,
}

impl TrustState {
    pub fn needs_an_answer(self) -> bool {
        matches!(self, TrustState::Untrusted | TrustState::Changed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTrustParams {
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTrust {
    pub folder: PathBuf,
    pub repo: Option<RepoId>,
    pub state: TrustState,
    pub digest: String,
    pub items: Vec<TrustItem>,
    pub changes: Vec<TrustChange>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustItem {
    pub path: PathBuf,
    pub lines: Vec<String>,
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustChange {
    pub path: PathBuf,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub change: LineChange,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineChange {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTrustSetParams {
    pub folder: PathBuf,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTrustNotice {
    pub folder: PathBuf,
    pub repo: Option<RepoId>,
    pub state: TrustState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustChangedData {
    pub folder: PathBuf,
    pub digest: String,
}

impl RpcError {
    pub fn trust_changed(folder: &Path, digest: &str) -> RpcError {
        RpcError::new(
            code::TRUST_CHANGED,
            "The repo's config changed while you looked at it. Look again.",
        )
        .with_data(TrustChangedData {
            folder: folder.to_path_buf(),
            digest: digest.to_string(),
        })
    }
}

impl Client {
    pub fn get_repo_trust(&self, folder: &Path) -> Result<RepoTrust, CallError> {
        let params = RepoTrustParams {
            folder: folder.to_path_buf(),
        };
        self.call_with(method::REPO_TRUST_GET, &params)
    }

    pub fn set_repo_trust(&self, folder: &Path, digest: &str) -> Result<Empty, CallError> {
        let params = RepoTrustSetParams {
            folder: folder.to_path_buf(),
            digest: digest.to_string(),
        };
        self.call_with(method::REPO_TRUST_SET, &params)
    }
}
