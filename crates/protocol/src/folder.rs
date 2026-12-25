use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::types::SessionId;
use crate::{code, method};

pub const UNDO_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderUndoParams {
    pub session: SessionId,
    pub folder: PathBuf,
    pub paths: Option<Vec<String>>,
    pub lose_yours: Option<String>,
    pub keep_yours: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderRedoParams {
    pub session: SessionId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PutBack {
    pub files: Vec<String>,
    pub more_files: u32,
    pub not_put_back: Vec<NotPutBack>,
    pub more_not_put_back: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotPutBack {
    pub path: String,
    #[serde(flatten)]
    pub why: WhyNotPutBack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum WhyNotPutBack {
    ChangedAgain,
    InTheWay { what: String },
    NoCopy,
    Failed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YourChangesData {
    pub files: Vec<String>,
    pub more_files: u32,
    pub after: Option<ArmId>,
    pub revision: Option<String>,
}

impl YourChangesData {
    pub fn count(&self) -> usize {
        self.files.len() + self.more_files as usize
    }
}

impl RpcError {
    pub fn undo_loses_your_changes(data: YourChangesData) -> RpcError {
        let message = "Undo would also take back changes you made after the arm.";
        RpcError::new(code::YOUR_CHANGES, message).with_data(data)
    }

    pub fn redo_loses_your_changes(data: YourChangesData) -> RpcError {
        let message = "Something changed after the undo, so tako can't redo it.";
        RpcError::new(code::YOUR_CHANGES, message).with_data(data)
    }

    pub fn undo_runs() -> RpcError {
        let message = "An undo runs in this folder. Try again when it's done.";
        RpcError::new(code::ARM_BUSY, message)
    }

    pub fn system_protection_is_off_for_undo() -> RpcError {
        let message = "Undo needs System Integrity Protection, and it's off on this Mac. Without it, tako can't tell its own app from another program. Turn it on in macOS Recovery.";
        RpcError::new(code::ONLY_THE_APP, message)
    }
}

impl Client {
    pub fn undo_in_folder(&self, params: &FolderUndoParams) -> Result<PutBack, CallError> {
        self.call_as_app_within(UNDO_TIMEOUT, method::FOLDER_UNDO, params)
    }

    pub fn redo_in_folder(&self, params: &FolderRedoParams) -> Result<PutBack, CallError> {
        self.call_as_app_within(UNDO_TIMEOUT, method::FOLDER_REDO, params)
    }
}
