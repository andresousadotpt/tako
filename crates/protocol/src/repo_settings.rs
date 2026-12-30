use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::{FileError, RepoId};
use crate::types::Empty;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearningDial {
    Ship,
    #[default]
    Balanced,
    Learn,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RepoSettingsList {
    pub repos: Vec<RepoSettings>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepoSettings {
    pub repo: RepoId,
    pub learning_dial: Value,
    pub default_loop: Value,
    pub error: Option<FileError>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepoSettingsSetParams {
    pub repo: RepoId,
    #[serde(flatten)]
    pub setting: RepoSetting,
    pub shown: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "setting", content = "value", rename_all = "snake_case")]
pub enum RepoSetting {
    LearningDial(Option<LearningDial>),
    DefaultLoop(Option<String>),
}

impl RepoSetting {
    pub fn value(&self) -> Value {
        match self {
            RepoSetting::LearningDial(dial) => json!(dial),
            RepoSetting::DefaultLoop(name) => json!(name),
        }
    }
}

impl Client {
    pub fn list_repo_settings(&self) -> Result<RepoSettingsList, CallError> {
        self.call(method::REPO_SETTINGS_LIST, None)
    }

    pub fn set_repo_setting(&self, params: &RepoSettingsSetParams) -> Result<Empty, CallError> {
        self.call_with(method::REPO_SETTINGS_SET, params)
    }
}
