use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::task::DiffSide;
use crate::types::SessionId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffGetParams {
    pub session: SessionId,
    pub worktree: PathBuf,
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiff {
    pub patch: String,
    pub words: Vec<ChangedWords>,
    pub no_text: Option<NoText>,
    pub no_lines: Option<NoLines>,
    pub revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedWords {
    pub side: DiffSide,
    pub line: u32,
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoText {
    Binary,
    TooBig,
    Submodule,
    Filtered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoLines {
    NotUtf8,
    LineEndings,
}

impl Client {
    pub fn file_diff(
        &self,
        session: &SessionId,
        worktree: &Path,
        path: &str,
    ) -> Result<FileDiff, CallError> {
        let params = DiffGetParams {
            session: session.clone(),
            worktree: worktree.to_path_buf(),
            path: path.to_string(),
        };
        self.call_with(method::DIFF_GET, &params)
    }
}

pub fn quoted_name(prefix: &str, name: &str) -> String {
    let mut quoted = format!("\"{prefix}");
    for letter in name.chars() {
        match letter {
            '"' | '\\' => quoted.extend(['\\', letter]),
            letter if letter.is_ascii_control() => {
                quoted.push_str(&format!("\\{:03o}", u32::from(letter)));
            }
            letter => quoted.push(letter),
        }
    }
    quoted.push('"');
    quoted
}
