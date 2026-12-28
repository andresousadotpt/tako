use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::method;
use crate::storage::RepoId;
use crate::types::SessionId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityRow {
    pub turn: u32,
    pub at: String,
    pub arm: ArmId,
    pub arm_file: Option<String>,
    pub name: String,
    pub repos: Vec<RepoId>,
    pub actions: u32,
    pub state: TurnState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum TurnState {
    Works { does: Option<String> },
    Ended(EndedTurn),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndedTurn {
    pub how: HowItEnded,
    pub files_read: u32,
    pub changed: Option<LinesChanged>,
    pub says: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HowItEnded {
    Done,
    Failed,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinesChanged {
    pub files: u32,
    pub only_file: Option<String>,
    pub added: u32,
    pub removed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityListParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityListResult {
    pub rows: Vec<ActivityRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityChanged {
    pub session: SessionId,
    pub row: ActivityRow,
}

impl Client {
    pub fn list_activity(&self, session: &SessionId) -> Result<ActivityListResult, CallError> {
        let params = ActivityListParams {
            session: session.clone(),
        };
        self.call_with(method::ACTIVITY_LIST, &params)
    }
}
