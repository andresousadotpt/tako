use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::code;
use crate::error::RpcError;
use crate::method;
use crate::types::{Empty, SessionId};

pub const CANCELLED: &str = "cancelled";

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PermissionId(pub String);

impl fmt::Display for PermissionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PermissionAsked {
    pub permission: PermissionId,
    pub session: SessionId,
    pub arm: ArmId,
    pub tool_call: Value,
    pub options: Value,
    pub suggested: Vec<String>,
    pub repo_folder: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionAnswerParams {
    pub permission: PermissionId,
    pub option: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PermissionListResult {
    pub permissions: Vec<PermissionAsked>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionClosed {
    pub permission: PermissionId,
    pub outcome: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionNotOfferedData {
    pub permission: PermissionId,
    pub option: String,
    pub offered: Vec<String>,
}

impl RpcError {
    pub fn option_not_offered(
        permission: &PermissionId,
        option: &str,
        offered: &[String],
    ) -> RpcError {
        let message = format!(
            "Permission {permission} doesn't offer the option {option}. Pick one of its option IDs: {}.",
            offered.join(", ")
        );
        RpcError::new(code::OPTION_NOT_OFFERED, message).with_data(OptionNotOfferedData {
            permission: permission.clone(),
            option: option.to_string(),
            offered: offered.to_vec(),
        })
    }
}

impl Client {
    pub fn answer_permission(
        &self,
        permission: &PermissionId,
        option: &str,
    ) -> Result<Empty, CallError> {
        let params = PermissionAnswerParams {
            permission: permission.clone(),
            option: option.to_string(),
        };
        self.call_with(method::PERMISSION_ANSWER, &params)
    }

    pub fn list_permissions(
        &self,
        session: Option<&SessionId>,
    ) -> Result<PermissionListResult, CallError> {
        let params = PermissionListParams {
            session: session.cloned(),
        };
        self.call_with(method::PERMISSION_LIST, &params)
    }
}
