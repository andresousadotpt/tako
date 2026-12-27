use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::definition::DefinitionPlace;
use crate::method;
use crate::model::ModelSetting;
use crate::storage::FileError;
use crate::types::{Empty, SessionId};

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
    pub place: DefinitionPlace,
    pub content: ArmFileContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmFileListParams {
    pub folders: Vec<PathBuf>,
    pub session: Option<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "in")]
pub enum ArmOffPlace {
    Session { session: SessionId },
    Repo { folder: PathBuf },
    You,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmIsOff {
    pub name: String,
    pub place: ArmOffPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmSetOffParams {
    pub name: String,
    pub is_off: bool,
    pub place: ArmOffPlace,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmFileList {
    pub files: Vec<ArmFile>,
    pub off: Vec<ArmIsOff>,
    pub not_trusted: Vec<PathBuf>,
}

impl Client {
    pub fn list_arm_files(&self, params: &ArmFileListParams) -> Result<ArmFileList, CallError> {
        self.call_with(method::ARM_FILE_LIST, params)
    }

    pub fn set_arm_off(&self, params: &ArmSetOffParams) -> Result<Empty, CallError> {
        self.call_with(method::ARM_FILE_SET_OFF, params)
    }
}
