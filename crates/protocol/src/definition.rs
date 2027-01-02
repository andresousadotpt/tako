use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::code;
use crate::error::RpcError;
use crate::mcp_server::NameTakenData;
use crate::method;

pub fn is_a_name(name: &str) -> bool {
    name.split('-').all(|part| {
        let mut letters = part.chars();
        !part.is_empty() && letters.all(|one| one.is_ascii_lowercase() || one.is_ascii_digit())
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "source")]
pub enum DefinitionPlace {
    Shipped,
    Yours { path: PathBuf },
    Repo { folder: PathBuf, path: PathBuf },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefinitionKind {
    Arm,
    Loop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "in")]
pub enum NewDefinitionPlace {
    You,
    Repo { folder: PathBuf },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyOf {
    pub name: String,
    pub place: DefinitionPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionCreateParams {
    pub kind: DefinitionKind,
    pub name: String,
    pub place: NewDefinitionPlace,
    pub copy_of: Option<CopyOf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionCreated {
    pub path: PathBuf,
}

impl RpcError {
    pub fn definition_taken(name: &str, file: PathBuf) -> RpcError {
        let file_name = file.file_name().unwrap_or_default().to_string_lossy();
        let message = format!("{file_name} is already there. Pick another name.");
        RpcError::new(code::NAME_TAKEN, message).with_data(NameTakenData {
            name: name.to_string(),
            file,
        })
    }
}

impl Client {
    pub fn create_definition(
        &self,
        params: &DefinitionCreateParams,
    ) -> Result<DefinitionCreated, CallError> {
        self.call_with(method::DEFINITION_CREATE, params)
    }
}
