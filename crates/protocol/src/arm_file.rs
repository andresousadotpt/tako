use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::model::ModelSetting;
use crate::storage::FileError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmTool {
    Read,
    Edit,
    Run,
    Fetch,
    Mcp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "source")]
pub enum ArmFilePlace {
    Shipped,
    Yours { path: PathBuf },
    Repo { folder: PathBuf, path: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmFields {
    pub shown_name: Option<String>,
    pub tools: Vec<ArmTool>,
    pub model: Option<ModelSetting>,
    pub replaces: Option<String>,
    pub stage: Option<String>,
    pub changes: Vec<String>,
    pub writes_plan: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArmFileContent {
    Arm(ArmFields),
    Error(FileError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmFile {
    pub name: String,
    pub place: ArmFilePlace,
    pub content: ArmFileContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmFileListParams {
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmFileList {
    pub files: Vec<ArmFile>,
}

impl Client {
    pub fn list_arm_files(&self, folders: Vec<PathBuf>) -> Result<ArmFileList, CallError> {
        self.call_with(method::ARM_FILE_LIST, &ArmFileListParams { folders })
    }
}
