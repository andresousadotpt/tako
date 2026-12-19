use serde::{Deserialize, Serialize};

use crate::agent::PermissionMode;
use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::types::SessionId;
use crate::{code, method};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSetModeParams {
    pub session: SessionId,
    pub mode: PermissionMode,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSetModeResult {
    pub arms: Vec<ArmModeOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmModeOutcome {
    pub arm: ArmId,
    pub outcome: ModeOutcome,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeOutcome {
    Set,
    AfterTurn,
    NotOffered,
    Failed,
    SetByAgent,
}

impl ModeOutcome {
    pub fn took(self) -> bool {
        matches!(self, ModeOutcome::Set | ModeOutcome::AfterTurn)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmMode {
    pub arm: ArmId,
    pub mode: Option<PermissionMode>,
    pub grayed_out: Vec<GrayedOutMode>,
    pub reason: Option<String>,
    #[serde(default)]
    pub deny_warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrayedOutMode {
    pub mode: PermissionMode,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeNotOfferedData {
    pub mode: PermissionMode,
}

impl RpcError {
    pub fn mode_not_offered(mode: PermissionMode) -> RpcError {
        let message = format!("No arm in the session offers {}.", mode.name());
        RpcError::new(code::MODE_NOT_OFFERED, message).with_data(ModeNotOfferedData { mode })
    }
}

impl Client {
    pub fn set_session_mode(
        &self,
        session: &SessionId,
        mode: PermissionMode,
    ) -> Result<SessionSetModeResult, CallError> {
        let params = SessionSetModeParams {
            session: session.clone(),
            mode,
        };
        self.call_with(method::SESSION_SET_MODE, &params)
    }
}
