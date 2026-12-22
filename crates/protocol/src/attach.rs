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
pub struct ArmInCliData {
    #[serde(flatten)]
    pub busy: ArmBusyData,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArmCliStartedParams {
    pub arm: ArmId,
    pub process: u32,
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

    pub fn arm_in_cli(arm: &ArmId, process: Option<u32>) -> RpcError {
        let busy = ArmBusyData {
            arm: arm.clone(),
            attached: true,
        };
        let Some(process) = process else {
            return RpcError::arm_busy(busy);
        };
        let message = format!(
            "{arm} is open in its agent's CLI (process {process}). Exit the CLI, or end that process, to use the arm in tako."
        );
        RpcError::new(code::ARM_BUSY, message).with_data(ArmInCliData {
            busy,
            process: Some(process),
        })
    }

    pub fn no_attach(data: NoAttachData, shown_name: &str) -> RpcError {
        let message =
            format!("The {shown_name} profile has no attach command, so the arm stays in tako.");
        RpcError::new(code::NO_ATTACH, message).with_data(data)
    }
}

impl Client {
    pub fn attach_arm(&self, arm: &ArmId) -> Result<ArmAttachResult, CallError> {
        self.call_with(method::ARM_ATTACH, &ArmParams { arm: arm.clone() })
    }

    pub fn arm_cli_started(&self, arm: &ArmId, process: u32) -> Result<Empty, CallError> {
        let params = ArmCliStartedParams {
            arm: arm.clone(),
            process,
        };
        self.call_with(method::ARM_CLI_STARTED, &params)
    }

    pub fn detach_arm(&self, arm: &ArmId) -> Result<Empty, CallError> {
        self.call_with(method::ARM_DETACH, &ArmParams { arm: arm.clone() })
    }
}
