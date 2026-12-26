use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::method;
use crate::types::SessionId;

pub const LINES_ABOVE: usize = 60;
pub const LINES_BELOW: usize = 20;
pub const AGENT_TIMEOUT: Duration = Duration::from_secs(30);
const CALL_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhostPredictionAskParams {
    pub session: SessionId,
    pub path: PathBuf,
    pub line: u32,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum GhostPrediction {
    Line { text: String, from: Predictor },
    Nothing,
    NotInThisFile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Predictor {
    Arm(ArmId),
    Agent(String),
}

impl Client {
    pub fn predict_line(
        &self,
        params: &GhostPredictionAskParams,
    ) -> Result<GhostPrediction, CallError> {
        self.call_with_within(CALL_TIMEOUT, method::GHOST_PREDICTION_ASK, params)
    }
}
