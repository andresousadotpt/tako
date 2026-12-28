use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::task::TaskId;
use crate::types::{Empty, SessionId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Retro {
    Open,
    Saved,
    Over,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum RetroReply {
    Save { text: String },
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRetroParams {
    pub session: SessionId,
    pub task: TaskId,
    pub reply: RetroReply,
}

impl Client {
    pub fn answer_retro(&self, params: &TaskRetroParams) -> Result<Empty, CallError> {
        self.call_with(method::TASK_RETRO, params)
    }
}
