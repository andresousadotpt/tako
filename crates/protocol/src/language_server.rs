use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::trust::DiffLine;
use crate::types::{Empty, SessionId};
use crate::{code, method};

pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(15);
pub const MAX_PROBLEMS: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Rust,
    Typescript,
}

impl Language {
    pub fn of(path: &Path) -> Option<Language> {
        match path.extension()?.to_str()? {
            "rs" => Some(Language::Rust),
            "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => {
                Some(Language::Typescript)
            }
            _ => None,
        }
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum RunIn {
    #[default]
    Off,
    YourFolder,
    Everywhere,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServerState {
    Ask,
    Off,
    Changed,
    NotInstalled,
    Starting,
    Running,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OffReason {
    NoRepo,
    Untrusted,
    YourChoice,
    ArmsWorktree,
    RustAnalyzerToml,
}

impl OffReason {
    pub fn name(self) -> &'static str {
        match self {
            OffReason::NoRepo => "no_repo",
            OffReason::Untrusted => "untrusted",
            OffReason::YourChoice => "your_choice",
            OffReason::ArmsWorktree => "arms_worktree",
            OffReason::RustAnalyzerToml => "rust_analyzer_toml",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServer {
    pub worktree: PathBuf,
    pub language: Language,
    pub program: String,
    pub state: ServerState,
    pub reason: Option<String>,
    pub install: Option<String>,
    pub repo_code: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TextPlace {
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePlace {
    pub path: PathBuf,
    pub at: TextPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextEdit {
    pub start: usize,
    pub old_end: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerOpenParams {
    pub session: SessionId,
    pub path: PathBuf,
    pub version: i32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerEditParams {
    pub path: PathBuf,
    pub version: i32,
    pub edits: Vec<TextEdit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerPathParams {
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Definition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerPlacesParams {
    pub path: PathBuf,
    pub version: i32,
    pub at: TextPlace,
    pub kind: PlaceKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerPlaces {
    pub version: i32,
    pub places: Vec<FilePlace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerHoverParams {
    pub path: PathBuf,
    pub version: i32,
    pub at: TextPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerHover {
    pub version: i32,
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerChoicesParams {
    pub session: SessionId,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerChoices {
    pub language: Language,
    pub run_in: Option<RunIn>,
    pub repo_code: Option<RunIn>,
    pub digest: String,
    pub program_files: Vec<ProgramFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramFile {
    pub path: PathBuf,
    pub diff: Vec<DiffLine>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerChooseParams {
    pub session: SessionId,
    pub path: PathBuf,
    pub run_in: RunIn,
    pub repo_code: RunIn,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerStartParams {
    pub worktree: PathBuf,
    pub language: Language,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
    Hint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub start: TextPlace,
    pub end: TextPlace,
    pub severity: Severity,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerProblems {
    pub path: PathBuf,
    pub version: i32,
    pub problems: Vec<Problem>,
}

impl RpcError {
    pub fn language_server_not_ready(server: &LanguageServer) -> RpcError {
        RpcError::new(
            code::LANGUAGE_SERVER_NOT_READY,
            format!("{} isn't ready.", server.program),
        )
        .with_data(server)
    }
}

impl Client {
    pub fn open_text(
        &self,
        params: &LanguageServerOpenParams,
    ) -> Result<LanguageServer, CallError> {
        self.call_with(method::LANGUAGE_SERVER_OPEN, params)
    }

    pub fn edit_text(&self, params: &LanguageServerEditParams) -> Result<Empty, CallError> {
        self.call_with(method::LANGUAGE_SERVER_EDIT, params)
    }

    pub fn text_saved(&self, path: &Path) -> Result<Empty, CallError> {
        self.call_with(method::LANGUAGE_SERVER_SAVE, &path_params(path))
    }

    pub fn close_text(&self, path: &Path) -> Result<Empty, CallError> {
        self.call_with(method::LANGUAGE_SERVER_CLOSE, &path_params(path))
    }

    pub fn find_places(
        &self,
        params: &LanguageServerPlacesParams,
    ) -> Result<LanguageServerPlaces, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_PLACES, params)
    }

    pub fn hover(
        &self,
        params: &LanguageServerHoverParams,
    ) -> Result<LanguageServerHover, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_HOVER, params)
    }

    pub fn language_server_choices(
        &self,
        params: &LanguageServerChoicesParams,
    ) -> Result<LanguageServerChoices, CallError> {
        self.call_with(method::LANGUAGE_SERVER_CHOICES, params)
    }

    pub fn choose_language_server(
        &self,
        params: &LanguageServerChooseParams,
    ) -> Result<LanguageServer, CallError> {
        self.call_with(method::LANGUAGE_SERVER_CHOOSE, params)
    }

    pub fn start_language_server(
        &self,
        params: &LanguageServerStartParams,
    ) -> Result<LanguageServer, CallError> {
        self.call_with(method::LANGUAGE_SERVER_START, params)
    }
}

fn path_params(path: &Path) -> LanguageServerPathParams {
    LanguageServerPathParams {
        path: path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_has_the_language_of_its_ending() {
        let language = |path: &str| Language::of(Path::new(path));
        assert_eq!(language("src/lib.rs"), Some(Language::Rust));
        for name in ["a.ts", "a.tsx", "a.d.ts", "a.mts", "a.cts"] {
            assert_eq!(language(name), Some(Language::Typescript), "{name}");
        }
        for name in ["a.js", "a.jsx", "a.mjs", "a.cjs"] {
            assert_eq!(language(name), Some(Language::Typescript), "{name}");
        }
        assert_eq!(language("README.md"), None);
        assert_eq!(language("Makefile"), None);
    }

    #[test]
    fn an_off_reason_has_one_name() {
        for reason in [
            OffReason::NoRepo,
            OffReason::Untrusted,
            OffReason::YourChoice,
            OffReason::ArmsWorktree,
            OffReason::RustAnalyzerToml,
        ] {
            assert_eq!(serde_json::to_value(reason).unwrap(), reason.name());
        }
    }

    #[test]
    fn everywhere_is_wider_than_your_folder_and_off_is_the_narrowest() {
        assert!(RunIn::Off < RunIn::YourFolder);
        assert!(RunIn::YourFolder < RunIn::Everywhere);
    }
}
