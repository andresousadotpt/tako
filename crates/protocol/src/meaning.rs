use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::types::Empty;

pub const VECTOR_BYTES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelAsk {
    Document(String),
    Query(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelAnswer {
    Ready,
    Vector(Vec<i8>),
    Failed(String),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeaningState {
    #[default]
    Off,
    Waiting,
    Download,
    NoModel,
    Reading,
    Paused,
    Ready,
    Stopped,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meaning {
    pub state: MeaningState,
    pub done: u64,
    pub total: u64,
    pub seconds_left: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadAgainParams {
    pub root: PathBuf,
}

impl Client {
    pub fn read_again(&self, params: &ReadAgainParams) -> Result<Empty, CallError> {
        let params = serde_json::to_value(params).map_err(CallError::Json)?;
        self.call(method::INDEX_READ_AGAIN, Some(params))
    }
}
