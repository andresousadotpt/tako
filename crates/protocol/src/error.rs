use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::code;
use crate::types::{
    BadFolderData, DrainingData, InvalidParamsData, MismatchData, NotFoundData, StopReason,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i32, message: impl Into<String>) -> RpcError {
        RpcError {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(mut self, data: impl Serialize) -> RpcError {
        self.data = serde_json::to_value(data).ok();
        self
    }

    pub fn data_as<T: serde::de::DeserializeOwned>(&self) -> Option<T> {
        self.data
            .clone()
            .and_then(|data| serde_json::from_value(data).ok())
    }

    pub fn parse_error() -> RpcError {
        RpcError::new(code::PARSE_ERROR, "The message isn't valid JSON.")
    }

    pub fn invalid_request(message: impl Into<String>) -> RpcError {
        RpcError::new(code::INVALID_REQUEST, message)
    }

    pub fn method_not_found(method: &str) -> RpcError {
        RpcError::new(code::METHOD_NOT_FOUND, format!("No method named {method}."))
    }

    pub fn invalid_params(field: &str) -> RpcError {
        RpcError::new(
            code::INVALID_PARAMS,
            format!("The {field} param is missing or has the wrong type."),
        )
        .with_data(InvalidParamsData {
            field: field.to_string(),
        })
    }

    pub fn internal(message: impl Into<String>) -> RpcError {
        RpcError::new(code::INTERNAL_ERROR, message)
    }

    pub fn hello_first() -> RpcError {
        RpcError::new(
            code::HELLO_FIRST,
            "Say takod.hello with the same protocol first.",
        )
    }

    pub fn protocol_mismatch(client_protocol: u32, data: MismatchData) -> RpcError {
        RpcError::new(
            code::PROTOCOL_MISMATCH,
            format!(
                "takod runs protocol {}, but this client needs {client_protocol}.",
                data.takod_protocol
            ),
        )
        .with_data(data)
    }

    pub fn draining(reason: StopReason) -> RpcError {
        RpcError::new(
            code::DRAINING,
            "takod is about to quit, so it starts no new work.",
        )
        .with_data(DrainingData { reason })
    }

    pub fn not_found(kind: &str, id: &str) -> RpcError {
        RpcError::new(code::NOT_FOUND, format!("No {kind} with ID {id}.")).with_data(NotFoundData {
            kind: kind.to_string(),
            id: id.to_string(),
        })
    }

    pub fn secret_store(reason: impl fmt::Display) -> RpcError {
        RpcError::new(
            code::SECRET_STORE,
            format!("The secret store failed: {reason}."),
        )
    }

    pub fn only_the_app() -> RpcError {
        RpcError::new(code::ONLY_THE_APP, "Only the tako app can use terminals.")
    }

    pub fn bad_folder(path: &Path) -> RpcError {
        RpcError::new(
            code::BAD_FOLDER,
            format!("No folder at {}.", path.display()),
        )
        .with_data(BadFolderData {
            path: path.to_path_buf(),
        })
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for RpcError {}
