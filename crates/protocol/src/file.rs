use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::RepoId;
use crate::types::SessionId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFindParams {
    pub session: SessionId,
    pub query: String,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFindResult {
    pub files: Vec<FoundFile>,
    pub failed: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundFile {
    pub folder: PathBuf,
    pub path: PathBuf,
    pub repo: Option<RepoId>,
}

impl Client {
    pub fn find_files(&self, params: &FileFindParams) -> Result<FileFindResult, CallError> {
        self.call_with(method::FILE_FIND, params)
    }
}
