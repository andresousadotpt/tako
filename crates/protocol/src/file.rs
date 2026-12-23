use std::ops::Range;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::language_server::{LineSpan, TextPlace};
use crate::method;
use crate::storage::RepoId;
use crate::types::SessionId;

pub const MAX_FILES_PER_FOLDER: usize = 500_000;
pub const MAX_FOUND_LINES: usize = 1_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFindParams {
    pub session: SessionId,
    pub query: String,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFindResult {
    pub files: Vec<FoundFile>,
    pub failed: Vec<PathBuf>,
    pub cut_short: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundFile {
    pub folder: PathBuf,
    pub path: PathBuf,
    pub repo: Option<RepoId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TextSearchId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSearchTextParams {
    pub session: SessionId,
    pub query: String,
    pub skip: Vec<PathBuf>,
    pub case: bool,
    pub word: bool,
    pub pattern: bool,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSearchTextResult {
    pub search: TextSearchId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextFound {
    pub search: TextSearchId,
    pub files: Vec<FileWithText>,
    pub searching: Vec<PathBuf>,
    pub failed: Vec<UnreadFolder>,
    pub cut_short: bool,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileWithText {
    pub folder: PathBuf,
    pub path: PathBuf,
    pub repo: Option<RepoId>,
    pub matches: Vec<LineWithText>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineWithText {
    pub at: TextPlace,
    pub text: String,
    pub spans: Vec<LineSpan>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadFolder {
    pub folder: PathBuf,
    pub reason: String,
}

impl LineWithText {
    pub fn new(
        at: TextPlace,
        text: String,
        spans: impl IntoIterator<Item = Range<usize>>,
    ) -> LineWithText {
        let small = |byte: usize| u32::try_from(byte).unwrap_or(u32::MAX);
        let spans = spans.into_iter().map(|span| LineSpan {
            start: small(span.start),
            end: small(span.end),
        });
        LineWithText {
            at,
            text,
            spans: spans.collect(),
        }
    }
}

impl Client {
    pub fn find_files(&self, params: &FileFindParams) -> Result<FileFindResult, CallError> {
        self.call_with(method::FILE_FIND, params)
    }

    pub fn search_text(
        &self,
        params: &FileSearchTextParams,
    ) -> Result<FileSearchTextResult, CallError> {
        self.call_with(method::FILE_SEARCH_TEXT, params)
    }
}
