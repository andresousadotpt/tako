use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::code;
use crate::definition::DefinitionPlace;
use crate::error::RpcError;
use crate::loop_file::{LoopEntry, LoopFields, LoopFileContent};
use crate::method;
use crate::model::ModelSetting;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LoopChange {
    Model { model: Option<ModelSetting> },
    Add { at: usize, entry: LoopEntry },
    Remove { at: usize },
    Move { from: usize, to: usize },
    Set { at: usize, entry: LoopEntry },
}

impl LoopChange {
    pub fn applied_to(&self, fields: &LoopFields) -> Option<LoopFields> {
        let mut fields = fields.clone();
        let entries = &mut fields.entries;
        let has = |at: usize| at < entries.len();
        match self {
            LoopChange::Model { model } => fields.model = model.clone(),
            LoopChange::Add { at, entry } if *at <= entries.len() => {
                entries.insert(*at, entry.clone())
            }
            LoopChange::Remove { at } if has(*at) => {
                entries.remove(*at);
            }
            LoopChange::Move { from, to } if has(*from) && has(*to) => {
                let moved = entries.remove(*from);
                entries.insert(*to, moved);
            }
            LoopChange::Set { at, entry } if has(*at) => entries[*at] = entry.clone(),
            _ => return None,
        }
        Some(fields)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LoopEdit {
    Change { change: LoopChange },
    Changes { changes: Vec<LoopChange> },
    Text { text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopReadParams {
    pub name: String,
    pub place: DefinitionPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopChangeParams {
    pub name: String,
    pub place: DefinitionPlace,
    pub hash: String,
    pub edit: LoopEdit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryLines {
    pub first: u64,
    pub last: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopText {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    pub text: String,
    pub hash: String,
    pub content: LoopFileContent,
    pub entry_lines: Vec<EntryLines>,
}

impl RpcError {
    pub fn loop_changed() -> RpcError {
        let message = "The file changed since you looked. Do your change again.";
        RpcError::new(code::LOOP_CHANGED, message)
    }
}

impl Client {
    pub fn read_loop(&self, params: &LoopReadParams) -> Result<LoopText, CallError> {
        self.call_with(method::LOOP_READ, params)
    }

    pub fn change_loop(&self, params: &LoopChangeParams) -> Result<LoopText, CallError> {
        self.call_with(method::LOOP_CHANGE, params)
    }
}
