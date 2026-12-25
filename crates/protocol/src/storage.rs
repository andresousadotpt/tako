use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::types::Empty;
use crate::{code, method};

pub type KeyPath = Vec<String>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileError {
    pub path: PathBuf,
    pub line: Option<u64>,
    pub column: Option<u64>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileCheckParams {
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileCheckResult {
    pub checked: Vec<PathBuf>,
    pub errors: Vec<FileError>,
    pub warnings: Vec<FileError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsGetResult {
    pub values: Value,
    pub error: Option<FileError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsSetParams {
    pub key: KeyPath,
    pub value: Value,
    pub shown: Value,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsChanged {
    pub keys: Vec<KeyPath>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingsConflictData {
    pub key: KeyPath,
    pub file_value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RepoId(pub String);

pub const LOCAL_HOST: &str = "local";
pub const FOLDER_HOST: &str = "folder";

impl RepoId {
    pub fn has_no_remote(&self) -> bool {
        self.host() == LOCAL_HOST
    }

    pub fn has_no_name(&self) -> bool {
        self.has_no_remote() || self.is_a_folder()
    }

    pub fn is_a_folder(&self) -> bool {
        self.host() == FOLDER_HOST
    }

    fn host(&self) -> &str {
        self.0.split('/').next().unwrap_or_default()
    }
}

impl fmt::Display for RepoId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoIdentifyParams {
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoIdentifyResult {
    pub repo: Option<RepoId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoBranchParams {
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoBranchResult {
    pub branch: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoListResult {
    pub repos: Vec<ListedRepo>,
    #[serde(default)]
    pub last_used: BTreeMap<PathBuf, u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedRepo {
    pub repo: RepoId,
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileVaultState {
    On,
    Off,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileVaultCheckResult {
    pub state: FileVaultState,
    pub warn: bool,
}

impl RpcError {
    pub fn settings_conflict(key: KeyPath, file_value: Value) -> RpcError {
        RpcError::new(code::SETTINGS_CONFLICT, "Changed in the file.")
            .with_data(SettingsConflictData { key, file_value })
    }

    pub fn settings_broken(error: FileError) -> RpcError {
        RpcError::new(code::SETTINGS_BROKEN, "Fix settings.yaml first.").with_data(error)
    }
}

impl Client {
    pub fn get_settings(&self) -> Result<SettingsGetResult, CallError> {
        self.call(method::SETTINGS_GET, None)
    }

    pub fn set_setting(&self, params: &SettingsSetParams) -> Result<Empty, CallError> {
        let params = serde_json::to_value(params).map_err(CallError::Json)?;
        self.call(method::SETTINGS_SET, Some(params))
    }

    pub fn identify_repo(&self, path: PathBuf) -> Result<RepoIdentifyResult, CallError> {
        let params = serde_json::to_value(RepoIdentifyParams { path }).map_err(CallError::Json)?;
        self.call(method::REPO_IDENTIFY, Some(params))
    }

    pub fn repo_branch(&self, path: PathBuf) -> Result<RepoBranchResult, CallError> {
        self.call_with(method::REPO_BRANCH, &RepoBranchParams { path })
    }

    pub fn list_repos(&self) -> Result<RepoListResult, CallError> {
        self.call(method::REPO_LIST, None)
    }

    pub fn check_filevault(&self) -> Result<FileVaultCheckResult, CallError> {
        self.call(method::FILEVAULT_CHECK, None)
    }

    pub fn check_files(&self, folders: Vec<PathBuf>) -> Result<FileCheckResult, CallError> {
        self.call_with(method::FILE_CHECK, &FileCheckParams { folders })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repo_id_says_when_there_is_no_remote() {
        let has_no_remote = |id: &str| RepoId(id.to_string()).has_no_remote();
        assert!(has_no_remote("local/9f2c4e1"));
        assert!(!has_no_remote("github.com/acme/local"));
        assert!(!has_no_remote("local.example.com/acme/api"));
    }

    #[test]
    fn a_folder_id_isnt_a_repo() {
        let is_a_folder = |id: &str| RepoId(id.to_string()).is_a_folder();
        assert!(is_a_folder("folder/9f2c4e1"));
        assert!(!is_a_folder("local/9f2c4e1"));
        assert!(!is_a_folder("github.com/acme/folder"));
    }
}
