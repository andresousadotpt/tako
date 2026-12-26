use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::types::SessionId;
use crate::{code, method};

pub const SAVE_AS_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScratchSaveAsParams {
    pub session: SessionId,
    pub to: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScratchSaveAsResult {
    pub folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CantSaveThereData {
    pub to: PathBuf,
    pub why: WhyNotThere,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhyNotThere {
    NotEmpty,
    NotAFolder,
    HoldsTako,
    OnlyReads,
}

impl WhyNotThere {
    pub fn sentence(self, place: &str) -> String {
        match self {
            WhyNotThere::NotEmpty => format!("{place} isn't empty. Pick another place."),
            WhyNotThere::NotAFolder => format!("{place} isn't a folder. Pick another place."),
            WhyNotThere::HoldsTako => {
                format!("{place} is in tako's own folder. Pick another place.")
            }
            WhyNotThere::OnlyReads => {
                format!("Arms only read in {place} itself. Pick another place.")
            }
        }
    }
}

impl RpcError {
    pub fn cant_save_there(data: CantSaveThereData) -> RpcError {
        let message = data.why.sentence(&data.to.display().to_string());
        RpcError::new(code::CANT_SAVE_THERE, message).with_data(data)
    }

    pub fn cant_save_the_scratch_folder(reason: &str) -> RpcError {
        let message = format!("tako couldn't save the scratch folder: {reason}");
        RpcError::new(code::INTERNAL_ERROR, message)
    }

    pub fn a_save_runs() -> RpcError {
        let message = "tako saves the scratch folder. Try again when it's done.";
        RpcError::new(code::ARM_BUSY, message)
    }

    pub fn a_shell_runs_in_the_scratch_folder() -> RpcError {
        let message = "A shell runs in the scratch folder. End it, then save.";
        RpcError::new(code::ARM_BUSY, message)
    }

    pub fn system_protection_is_off_for_a_save() -> RpcError {
        let message = "Save as a folder needs System Integrity Protection, and it's off on this Mac. Without it, tako can't tell its own app from another program. Turn it on in macOS Recovery.";
        RpcError::new(code::ONLY_THE_APP, message)
    }
}

impl Client {
    pub fn save_as_a_folder(
        &self,
        params: &ScratchSaveAsParams,
    ) -> Result<ScratchSaveAsResult, CallError> {
        self.call_as_app_within(SAVE_AS_TIMEOUT, method::SCRATCH_SAVE_AS, params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_that_isnt_empty_says_so() {
        assert_eq!(
            WhyNotThere::NotEmpty.sentence("~/code/btree"),
            "~/code/btree isn't empty. Pick another place."
        );
    }
}
