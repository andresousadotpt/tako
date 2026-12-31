use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::storage::RepoId;
use crate::trust::DiffLine;
use crate::types::{Empty, SessionId};
use crate::{code, method};

pub const MAX_TEXT_BYTES: usize = 1024 * 1024;
pub const RUST_ANALYZER_TOML: &str = "rust-analyzer.toml";
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(15);
pub const MAX_PROBLEMS: usize = 1_000;
pub const MAX_PROBLEMS_IN_CLOSED_FILES: usize = 5_000;
pub const MAX_PLACES: usize = 500;
pub const MAX_SAME_SYMBOL: usize = 1_000;
pub const MAX_SYMBOLS: usize = 2_000;
pub const MAX_FOUND_SYMBOLS: usize = 50;
pub const MAX_COMPLETION_ROWS: usize = 50;
pub const MAX_FIXES: usize = 50;
pub const MAX_CALLS: usize = 500;
pub const MAX_HINTS: usize = 2_000;
pub const MAX_COLORS: usize = 10_000;
pub const MAX_ASKED_LINES: u32 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    Rust,
    Typescript,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::Typescript, Language::Rust];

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
    Untrusted,
    YourChoice,
    ArmsWorktree,
    RustAnalyzerToml,
    RepoProgram,
}

impl OffReason {
    pub fn without_repo_code(program_file: &Path, has_repo_programs: bool) -> Option<OffReason> {
        if program_file.ends_with(RUST_ANALYZER_TOML) {
            Some(OffReason::RustAnalyzerToml)
        } else {
            has_repo_programs.then_some(OffReason::RepoProgram)
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            OffReason::Untrusted => "untrusted",
            OffReason::YourChoice => "your_choice",
            OffReason::ArmsWorktree => "arms_worktree",
            OffReason::RustAnalyzerToml => "rust_analyzer_toml",
            OffReason::RepoProgram => "repo_program",
        }
    }
}

pub const LOOKING_FOR_THE_PROGRAM: &str = "looking_for_the_program";
pub const LACKS_YOUR_SHELLS_PATH: &str = "lacks_your_shells_path";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServer {
    pub worktree: PathBuf,
    pub language: Language,
    pub program: String,
    pub state: ServerState,
    pub reason: Option<String>,
    pub file: Option<PathBuf>,
    pub install: Option<String>,
    pub repo_code: bool,
}

impl LanguageServer {
    pub fn is_being_looked_for(&self) -> bool {
        self.state == ServerState::Starting
            && self.reason.as_deref() == Some(LOOKING_FOR_THE_PROGRAM)
    }

    pub fn lacks_your_shells_path(&self) -> bool {
        self.state == ServerState::NotInstalled
            && self.reason.as_deref() == Some(LACKS_YOUR_SHELLS_PATH)
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct TextPlace {
    pub line: u32,
    pub column: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextSpan {
    pub start: TextPlace,
    pub end: TextPlace,
}

impl TextSpan {
    pub fn contains(&self, at: TextPlace) -> bool {
        self.start <= at && at <= self.end
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineSpan {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilePlace {
    pub path: PathBuf,
    pub at: TextPlace,
    pub text: String,
    pub name: LineSpan,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Definition,
    Declaration,
    TypeDefinition,
    Implementation,
    Uses,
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
    pub total: usize,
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
pub struct LanguageServerSameSymbolParams {
    pub path: PathBuf,
    pub version: i32,
    pub at: TextPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerSameSymbol {
    pub version: i32,
    pub spans: Vec<TextSpan>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    Class,
    Constant,
    Constructor,
    Enum,
    EnumMember,
    Field,
    Function,
    Impl,
    Interface,
    Method,
    Module,
    Namespace,
    Property,
    Struct,
    Trait,
    Type,
    Variable,
    Variant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub span: TextSpan,
    pub at: TextPlace,
    pub children: Vec<FileSymbol>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerSymbolsParams {
    pub path: PathBuf,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerSymbols {
    pub version: i32,
    pub symbols: Vec<FileSymbol>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerFindSymbolsParams {
    pub session: SessionId,
    pub query: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub path: PathBuf,
    pub at: TextPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchedServer {
    pub server: LanguageServer,
    pub folder: PathBuf,
    pub repo: Option<RepoId>,
    pub no_answer: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerFoundSymbols {
    pub symbols: Vec<RepoSymbol>,
    pub servers: Vec<SearchedServer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompletionAsked {
    Typing,
    Key,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerCompleteParams {
    pub path: PathBuf,
    pub version: i32,
    pub at: TextPlace,
    pub asked: CompletionAsked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionRow {
    pub label: String,
    pub detail: Option<String>,
    pub span: TextSpan,
    pub text: String,
    pub needs_import: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerCompletion {
    pub version: i32,
    pub rows: Vec<CompletionRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerCompletionDocsParams {
    pub path: PathBuf,
    pub version: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionRowDocs {
    pub detail: Option<String>,
    pub code: Option<String>,
    pub docs: Option<String>,
    pub import: Vec<SpanEdit>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerCompletionDocs {
    pub version: i32,
    pub rows: Vec<CompletionRowDocs>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerSignatureParams {
    pub path: PathBuf,
    pub version: i32,
    pub at: TextPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    pub label: String,
    pub parameters: Vec<LineSpan>,
    pub active: Option<usize>,
    pub docs: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerSignature {
    pub version: i32,
    pub signature: Option<Signature>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpanEdit {
    pub span: TextSpan,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FixId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixKind {
    QuickFix,
    Refactoring,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerFixesParams {
    pub path: PathBuf,
    pub version: i32,
    pub span: TextSpan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fix {
    pub id: FixId,
    pub title: String,
    pub kind: FixKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerFixes {
    pub version: i32,
    pub fixes: Vec<Fix>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Indent {
    Tabs,
    Spaces(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerCanRenameParams {
    pub path: PathBuf,
    pub version: i32,
    pub at: TextPlace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerCanRename {
    pub version: i32,
    pub name: TextSpan,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditAction {
    Rename { at: TextPlace, name: String },
    Fix { id: FixId },
    Format { indent: Indent },
    OrganizeImports,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerMakeEditsParams {
    pub path: PathBuf,
    pub version: i32,
    pub action: EditAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditBase {
    Version(i32),
    Hash(String),
    Create,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEdits {
    pub path: PathBuf,
    pub base: EditBase,
    pub rename_from: Option<PathBuf>,
    pub edits: Vec<SpanEdit>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditSet {
    pub files: Vec<FileEdits>,
    pub new_name: Option<TextSpan>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CantEditReason {
    OutsideWorktree,
    Overlap,
    Changed,
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CantMakeEdit {
    pub reason: CantEditReason,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CallId(pub u64);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallDirection {
    #[default]
    Callers,
    Callees,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallsOf {
    At(TextPlace),
    Call(CallId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerCallsParams {
    pub path: PathBuf,
    pub version: i32,
    pub of: CallsOf,
    pub direction: CallDirection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionCall {
    pub id: CallId,
    pub name: String,
    pub path: PathBuf,
    pub at: TextSpan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerCalls {
    pub version: i32,
    pub function: Option<CallId>,
    pub total: usize,
    pub calls: Vec<FunctionCall>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LineRange {
    pub first: u32,
    pub last: u32,
}

impl LineRange {
    pub fn contains(&self, line: u32) -> bool {
        self.first <= line && line <= self.last
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerHintsParams {
    pub path: PathBuf,
    pub version: i32,
    pub lines: LineRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HintKind {
    Type,
    ParameterName,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hint {
    pub at: TextPlace,
    pub text: String,
    pub kind: HintKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerHints {
    pub version: i32,
    pub hints: Vec<Hint>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerHintsChanged {
    pub worktree: PathBuf,
    pub language: Language,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerColorsParams {
    pub path: PathBuf,
    pub version: i32,
    pub lines: LineRange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameKind {
    Type,
    Constant,
    Function,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColoredName {
    pub span: TextSpan,
    pub kind: NameKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerColors {
    pub version: i32,
    pub names: Vec<ColoredName>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerColorsChanged {
    pub worktree: PathBuf,
    pub language: Language,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerChoicesParams {
    pub session: SessionId,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerChoices {
    pub language: Language,
    pub has_repo: bool,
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
    pub repo_programs: Vec<RepoProgram>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoProgram {
    pub name: String,
    pub is_known: bool,
}

impl ProgramFile {
    pub fn off_without_repo_code(&self) -> Option<OffReason> {
        OffReason::without_repo_code(&self.path, !self.repo_programs.is_empty())
    }
}

impl LanguageServerChoices {
    pub fn first_that_needs_repo_code(&self) -> Option<&ProgramFile> {
        self.program_files
            .iter()
            .find(|file| file.off_without_repo_code().is_some())
    }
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
pub struct LanguageServerChoicesInARepoParams {
    pub repo: RepoId,
    pub language: Language,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerChoicesInARepo {
    pub choices: Option<LanguageServerChoices>,
    pub accepted_files: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerChooseInARepoParams {
    pub repo: RepoId,
    pub language: Language,
    pub run_in: RunIn,
    pub repo_code: RunIn,
    pub digest: String,
    pub shown_run_in: RunIn,
    pub shown_repo_code: RunIn,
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
    pub code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageServerProblems {
    pub path: PathBuf,
    pub version: Option<i32>,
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

    pub fn cant_make_edit(
        reason: CantEditReason,
        path: &Path,
        message: impl Into<String>,
    ) -> RpcError {
        RpcError::new(code::CANT_MAKE_EDIT, message).with_data(CantMakeEdit {
            reason,
            path: path.to_path_buf(),
        })
    }
}

impl Client {
    pub fn open_text(
        &self,
        params: &LanguageServerOpenParams,
    ) -> Result<LanguageServer, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_OPEN, params)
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

    pub fn same_symbol(
        &self,
        params: &LanguageServerSameSymbolParams,
    ) -> Result<LanguageServerSameSymbol, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_SAME_SYMBOL, params)
    }

    pub fn file_symbols(
        &self,
        params: &LanguageServerSymbolsParams,
    ) -> Result<LanguageServerSymbols, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_SYMBOLS, params)
    }

    pub fn find_symbols(
        &self,
        params: &LanguageServerFindSymbolsParams,
    ) -> Result<LanguageServerFoundSymbols, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_FIND_SYMBOLS, params)
    }

    pub fn complete(
        &self,
        params: &LanguageServerCompleteParams,
    ) -> Result<LanguageServerCompletion, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_COMPLETE, params)
    }

    pub fn completion_docs(
        &self,
        params: &LanguageServerCompletionDocsParams,
    ) -> Result<LanguageServerCompletionDocs, CallError> {
        self.call_with_within(
            ANSWER_TIMEOUT,
            method::LANGUAGE_SERVER_COMPLETION_DOCS,
            params,
        )
    }

    pub fn signature(
        &self,
        params: &LanguageServerSignatureParams,
    ) -> Result<LanguageServerSignature, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_SIGNATURE, params)
    }

    pub fn find_fixes(
        &self,
        params: &LanguageServerFixesParams,
    ) -> Result<LanguageServerFixes, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_FIXES, params)
    }

    pub fn can_rename(
        &self,
        params: &LanguageServerCanRenameParams,
    ) -> Result<LanguageServerCanRename, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_CAN_RENAME, params)
    }

    pub fn make_edits(&self, params: &LanguageServerMakeEditsParams) -> Result<EditSet, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_MAKE_EDITS, params)
    }

    pub fn find_calls(
        &self,
        params: &LanguageServerCallsParams,
    ) -> Result<LanguageServerCalls, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_CALLS, params)
    }

    pub fn find_colors(
        &self,
        params: &LanguageServerColorsParams,
    ) -> Result<LanguageServerColors, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_COLORS, params)
    }

    pub fn find_hints(
        &self,
        params: &LanguageServerHintsParams,
    ) -> Result<LanguageServerHints, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_HINTS, params)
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
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_CHOOSE, params)
    }

    pub fn language_server_choices_in_a_repo(
        &self,
        params: &LanguageServerChoicesInARepoParams,
    ) -> Result<LanguageServerChoicesInARepo, CallError> {
        self.call_with(method::LANGUAGE_SERVER_CHOICES_IN_A_REPO, params)
    }

    pub fn choose_language_server_in_a_repo(
        &self,
        params: &LanguageServerChooseInARepoParams,
    ) -> Result<Empty, CallError> {
        self.call_with(method::LANGUAGE_SERVER_CHOOSE_IN_A_REPO, params)
    }

    pub fn start_language_server(
        &self,
        params: &LanguageServerStartParams,
    ) -> Result<LanguageServer, CallError> {
        self.call_with_within(ANSWER_TIMEOUT, method::LANGUAGE_SERVER_START, params)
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
    fn a_span_holds_both_of_its_ends() {
        let place = |line, column| TextPlace { line, column };
        let span = TextSpan {
            start: place(1, 4),
            end: place(3, 1),
        };
        for inside in [place(1, 4), place(2, 90), place(3, 1)] {
            assert!(span.contains(inside), "{inside:?}");
        }
        for outside in [place(1, 3), place(3, 2), place(0, 9)] {
            assert!(!span.contains(outside), "{outside:?}");
        }
    }

    #[test]
    fn an_off_reason_has_one_name() {
        for reason in [
            OffReason::Untrusted,
            OffReason::YourChoice,
            OffReason::ArmsWorktree,
            OffReason::RustAnalyzerToml,
            OffReason::RepoProgram,
        ] {
            assert_eq!(serde_json::to_value(reason).unwrap(), reason.name());
        }
    }

    #[test]
    fn the_choices_say_which_file_needs_the_repos_own_code() {
        let file = |path: &str, programs: &[&str]| ProgramFile {
            path: PathBuf::from(path),
            diff: Vec::new(),
            problem: None,
            repo_programs: programs
                .iter()
                .map(|name| RepoProgram {
                    name: name.to_string(),
                    is_known: true,
                })
                .collect(),
        };
        let choices = |program_files| LanguageServerChoices {
            language: Language::Rust,
            has_repo: true,
            run_in: None,
            repo_code: None,
            digest: String::new(),
            program_files,
        };
        let plain = file("rust-toolchain.toml", &[]);
        let config = file(".cargo/config.toml", &["tools/rustc.sh"]);
        let settings = file("native/rust-analyzer.toml", &[]);
        assert_eq!(config.off_without_repo_code(), Some(OffReason::RepoProgram));
        assert_eq!(
            settings.off_without_repo_code(),
            Some(OffReason::RustAnalyzerToml)
        );
        assert_eq!(
            choices(vec![plain.clone()]).first_that_needs_repo_code(),
            None
        );
        let both = choices(vec![plain, config.clone(), settings]);
        assert_eq!(both.first_that_needs_repo_code(), Some(&config));
    }

    #[test]
    fn everywhere_is_wider_than_your_folder_and_off_is_the_narrowest() {
        assert!(RunIn::Off < RunIn::YourFolder);
        assert!(RunIn::YourFolder < RunIn::Everywhere);
    }
}
