use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::definition::DefinitionPlace;
use crate::method;
use crate::model::ModelSetting;
use crate::storage::FileError;
use crate::task::Intent;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopLearning {
    #[default]
    Auto,
    Full,
    None,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageRuns {
    #[default]
    Once,
    PerRepo,
    PerStep,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackTo {
    pub stage: String,
    pub most_times: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopStage {
    pub name: String,
    pub arms: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    pub runs: StageRuns,
    pub model: Option<ModelSetting>,
    pub on_fail: Option<BackTo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LoopEntry {
    Stage(LoopStage),
    PlanGate,
    CheckGate { text: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopFields {
    pub shown_name: Option<String>,
    pub intent: Option<Intent>,
    pub learning: LoopLearning,
    pub model: Option<ModelSetting>,
    pub entries: Vec<LoopEntry>,
}

impl LoopFields {
    pub fn stages(&self) -> impl Iterator<Item = &LoopStage> {
        self.entries.iter().filter_map(|entry| match entry {
            LoopEntry::Stage(stage) => Some(stage),
            LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopFileContent {
    Loop(LoopFields),
    Error(FileError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopFile {
    pub name: String,
    pub place: DefinitionPlace,
    pub content: LoopFileContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopListParams {
    pub folders: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopList {
    pub files: Vec<LoopFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runs_by_default: Option<String>,
}

impl Client {
    pub fn list_loops(&self, folders: Vec<PathBuf>) -> Result<LoopList, CallError> {
        self.call_with(method::LOOP_LIST, &LoopListParams { folders })
    }
}
