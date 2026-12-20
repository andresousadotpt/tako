use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::arm::{ArmId, ArmParams};
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::types::Empty;
use crate::{code, method};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmAttachResult {
    pub command: PathBuf,
    pub args: Vec<String>,
    pub folder: PathBuf,
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmBusyData {
    pub arm: ArmId,
    pub attached: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoAttachData {
    pub agent: String,
}

impl RpcError {
    pub fn arm_busy(data: ArmBusyData) -> RpcError {
        let message = if data.attached {
            format!(
                "{} is open in its agent's CLI. Exit the CLI to use the arm in tako.",
                data.arm
            )
        } else {
            format!(
                "{} is working on a prompt. Wait for it to end, or cancel it.",
                data.arm
            )
        };
        RpcError::new(code::ARM_BUSY, message).with_data(data)
    }

    pub fn no_attach(data: NoAttachData) -> RpcError {
        let message = format!(
            "The {} profile has no attach command, so the arm stays in tako.",
            data.agent
        );
        RpcError::new(code::NO_ATTACH, message).with_data(data)
    }
}

impl Client {
    pub fn attach_arm(&self, arm: &ArmId) -> Result<ArmAttachResult, CallError> {
        self.call_with(method::ARM_ATTACH, &ArmParams { arm: arm.clone() })
    }

    pub fn detach_arm(&self, arm: &ArmId) -> Result<Empty, CallError> {
        self.call_with(method::ARM_DETACH, &ArmParams { arm: arm.clone() })
    }
}
