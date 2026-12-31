use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::meaning::Meaning;
use crate::method;
use crate::note::NoteId;
use crate::storage::RepoId;
use crate::types::Empty;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocKind {
    Note,
    Memory,
    Fact,
    Episode,
    Knowledge,
}

impl DocKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DocKind::Note => "note",
            DocKind::Memory => "memory",
            DocKind::Fact => "fact",
            DocKind::Episode => "episode",
            DocKind::Knowledge => "knowledge",
        }
    }

    pub fn from_name(name: &str) -> Option<DocKind> {
        [
            DocKind::Note,
            DocKind::Memory,
            DocKind::Fact,
            DocKind::Episode,
            DocKind::Knowledge,
        ]
        .into_iter()
        .find(|kind| kind.as_str() == name)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocsSearchParams {
    pub query: String,
    #[serde(default)]
    pub kinds: Vec<DocKind>,
    pub bot: Option<String>,
    pub repo: Option<RepoId>,
    pub author: Option<String>,
    pub created_from: Option<String>,
    pub created_to: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocHit {
    pub path: PathBuf,
    pub kind: DocKind,
    pub note: Option<NoteId>,
    pub title: String,
    pub snippet: String,
    pub bot: Option<String>,
    pub repo: Option<RepoId>,
    pub author: Option<String>,
    pub created: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocsSearchResult {
    pub hits: Vec<DocHit>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeSearchParams {
    pub query: String,
    pub repo: Option<RepoId>,
    pub lang: Option<String>,
    pub limit: Option<u32>,
    pub by_meaning: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeHit {
    pub path: PathBuf,
    pub start_line: u32,
    pub end_line: u32,
    pub symbol: Option<String>,
    pub lang: Option<String>,
    pub repo: Option<RepoId>,
    pub line: Option<u32>,
    pub text: Option<String>,
    pub by_meaning: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeSearchResult {
    pub hits: Vec<CodeHit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RootKind {
    Tako,
    Library,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RootState {
    Ready,
    Indexing,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootStatus {
    pub root: PathBuf,
    pub kind: RootKind,
    pub state: RootState,
    pub files: u64,
    pub total: u64,
    pub error: Option<String>,
    pub meaning: Meaning,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexStatusResult {
    pub rebuilding: bool,
    pub roots: Vec<RootStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexProgress {
    pub root: PathBuf,
    pub files: u64,
    pub total: u64,
    pub state: RootState,
    pub meaning: Meaning,
}

impl Client {
    pub fn search_docs(&self, params: &DocsSearchParams) -> Result<DocsSearchResult, CallError> {
        let params = serde_json::to_value(params).map_err(CallError::Json)?;
        self.call(method::DOCS_SEARCH, Some(params))
    }

    pub fn search_code(&self, params: &CodeSearchParams) -> Result<CodeSearchResult, CallError> {
        let params = serde_json::to_value(params).map_err(CallError::Json)?;
        self.call(method::CODE_SEARCH, Some(params))
    }

    pub fn index_status(&self) -> Result<IndexStatusResult, CallError> {
        self.call(method::INDEX_STATUS, None)
    }

    pub fn rebuild_index(&self) -> Result<Empty, CallError> {
        self.call(method::INDEX_REBUILD, None)
    }
}

pub fn root_of(folder: &Path) -> PathBuf {
    let error = match fs::canonicalize(folder) {
        Ok(real) => return real,
        Err(error) => error,
    };
    let is_gone = error.kind() == ErrorKind::NotFound && folder.is_absolute();
    match (folder.parent(), folder.file_name()) {
        (Some(above), Some(name)) if is_gone => match fs::read_link(folder) {
            Ok(target) => root_of(&above.join(target)),
            Err(_) => root_of(above).join(name),
        },
        _ => folder.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn every_doc_kind_reads_back_from_its_name() {
        for kind in [
            DocKind::Note,
            DocKind::Memory,
            DocKind::Fact,
            DocKind::Episode,
            DocKind::Knowledge,
        ] {
            assert_eq!(DocKind::from_name(kind.as_str()), Some(kind));
        }
        assert_eq!(DocKind::from_name("chunk"), None);
    }

    #[test]
    fn search_params_need_only_a_query() {
        let params: DocsSearchParams = serde_json::from_str(r#"{"query":"retry"}"#).unwrap();
        assert_eq!(params.query, "retry");
        assert!(params.kinds.is_empty());
    }

    #[test]
    fn a_folder_has_the_same_root_when_it_is_gone() {
        let top = tempfile::tempdir().unwrap();
        let top = fs::canonicalize(top.path()).unwrap();
        let specs = top.join("disk/specs");
        fs::create_dir_all(&specs).unwrap();
        symlink(top.join("disk"), top.join("link-above")).unwrap();
        symlink("disk/specs", top.join("link")).unwrap();
        let written = [
            specs.clone(),
            top.join("link-above/specs"),
            top.join("link"),
        ];
        let have_one_root = || written.iter().all(|folder| root_of(folder) == specs);
        assert!(have_one_root());
        fs::remove_dir(&specs).unwrap();
        assert!(have_one_root());
    }

    #[test]
    fn a_folder_with_no_root_stays_as_written() {
        let top = tempfile::tempdir().unwrap();
        let top = fs::canonicalize(top.path()).unwrap();
        let circle = top.join("circle");
        symlink(&circle, &circle).unwrap();
        for folder in [circle.join("specs"), PathBuf::from("no/such/folder")] {
            assert_eq!(root_of(&folder), folder);
        }
    }
}
