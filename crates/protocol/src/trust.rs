use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmConfig {
    #[default]
    On,
    Off,
    OnAtNextStart,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustPlace {
    Folder(PathBuf),
    Arm(ArmId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTrustParams {
    #[serde(flatten)]
    pub place: TrustPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTrust {
    pub folder: PathBuf,
    pub arm: Option<ArmId>,
    pub repo: Option<RepoId>,
    pub state: TrustState,
    pub digest: String,
    pub items: Vec<TrustItem>,
    pub changes: Vec<TrustChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustItem {
    pub path: PathBuf,
    pub hash: String,
    pub lines: Vec<String>,
    pub line_count: u32,
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustChange {
    pub path: PathBuf,
    pub kind: ChangeKind,
    pub lines: Vec<DiffLine>,
    pub line_count: u32,
    pub added: u32,
    pub removed: u32,
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    New,
    Changed,
    Removed,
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
    #[serde(flatten)]
    pub place: TrustPlace,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTrustFileParams {
    #[serde(flatten)]
    pub place: TrustPlace,
    pub path: PathBuf,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTrustFile {
    pub runs: Vec<DiffRun>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffRun {
    pub change: LineChange,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoTrustNotice {
    pub folder: PathBuf,
    pub arm: Option<ArmId>,
    pub repo: Option<RepoId>,
    pub state: TrustState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustChangedData {
    pub folder: PathBuf,
    pub arm: Option<ArmId>,
    pub digest: String,
}

impl RepoTrust {
    pub fn place(&self) -> TrustPlace {
        TrustPlace::of(&self.folder, self.arm.as_ref())
    }
}

impl RepoTrustNotice {
    pub fn place(&self) -> TrustPlace {
        TrustPlace::of(&self.folder, self.arm.as_ref())
    }
}

impl TrustPlace {
    pub fn of(folder: &Path, arm: Option<&ArmId>) -> TrustPlace {
        arm.map_or_else(
            || TrustPlace::Folder(folder.to_path_buf()),
            |arm| TrustPlace::Arm(arm.clone()),
        )
    }

    pub fn arm(&self) -> Option<&ArmId> {
        match self {
            TrustPlace::Arm(arm) => Some(arm),
            TrustPlace::Folder(_) => None,
        }
    }
}

impl From<&Path> for TrustPlace {
    fn from(folder: &Path) -> TrustPlace {
        TrustPlace::Folder(folder.to_path_buf())
    }
}

impl From<&ArmId> for TrustPlace {
    fn from(arm: &ArmId) -> TrustPlace {
        TrustPlace::Arm(arm.clone())
    }
}

impl DiffRun {
    pub fn lines(&self) -> impl Iterator<Item = DiffLine> {
        self.text.split('\n').map(|text| DiffLine {
            change: self.change,
            text: text.to_string(),
        })
    }
}

impl RpcError {
    pub fn trust_changed(folder: &Path, arm: Option<&ArmId>, digest: &str) -> RpcError {
        RpcError::new(
            code::TRUST_CHANGED,
            "The config changed while you looked at it. Look again.",
        )
        .with_data(TrustChangedData {
            folder: folder.to_path_buf(),
            arm: arm.cloned(),
            digest: digest.to_string(),
        })
    }
}

impl Client {
    pub fn get_repo_trust(&self, place: impl Into<TrustPlace>) -> Result<RepoTrust, CallError> {
        let params = RepoTrustParams {
            place: place.into(),
        };
        self.call_with(method::REPO_TRUST_GET, &params)
    }

    pub fn get_repo_trust_file(
        &self,
        params: &RepoTrustFileParams,
    ) -> Result<RepoTrustFile, CallError> {
        self.call_with(method::REPO_TRUST_GET_FILE, params)
    }

    pub fn set_repo_trust(
        &self,
        place: impl Into<TrustPlace>,
        digest: &str,
    ) -> Result<Empty, CallError> {
        let params = RepoTrustSetParams {
            place: place.into(),
            digest: digest.to_string(),
        };
        self.call_with(method::REPO_TRUST_SET, &params)
    }
}
