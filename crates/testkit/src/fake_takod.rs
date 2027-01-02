use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use tako_protocol::activity::ActivityListResult;
use tako_protocol::agent::{AgentListResult, AgentUsedByResult, PermissionMode};
use tako_protocol::agent_catalog::AgentCatalog;
use tako_protocol::arm::{
    ArmHistoryResult, ArmId, ArmStartParams, ArmStartResult, SessionStopResult,
};
use tako_protocol::arm_file::{ArmFileList, ArmFileListParams, ArmSetOffParams};
use tako_protocol::ask::{ErrorAskParams, ErrorAskResult};
use tako_protocol::blank::TaskBlankParams;
use tako_protocol::bot::setup::{
    BotAddParams, BotAdded, BotSaveParams, BotSaved, BotSetFaceParams, ChangeFactParams,
    ForgetFactParams,
};
use tako_protocol::bot::{
    BotAllowParams, BotAnswerParams, BotId, BotList, BotMemory, BotMemoryParams, BotRuns,
    BotSendParams, BotSetOnParams, BotStarted, DropFactParams, KeepFactParams, SandboxCheck,
    UndoMemoryParams,
};
use tako_protocol::business_knowledge::{
    KeepRuleParams, KeepRuleResult, KeptRules, RuleInAPromptParams, RuleInAPromptResult,
};
use tako_protocol::client::CALL_TIMEOUT;
use tako_protocol::definition::{DefinitionCreateParams, DefinitionCreated};
use tako_protocol::diff::FileDiff;
use tako_protocol::explain::TaskExplainParams;
use tako_protocol::file::{
    FileFindParams, FileFindResult, FileSearchTextParams, FileSearchTextResult, FileWithText,
    TextFound, TextSearchId,
};
use tako_protocol::first_commit::{FirstCommit, FirstCommitParams, RepoMakeParams, RepoMakeResult};
use tako_protocol::folder::{FolderRedoParams, FolderUndoParams, PutBack};
use tako_protocol::ghost_prediction::{GhostPrediction, GhostPredictionAskParams};
use tako_protocol::git_host::{GitHostCheckResult, GitHostSetParams, HostType};
use tako_protocol::guess::TaskAnswerParams;
use tako_protocol::index::{
    CodeSearchParams, CodeSearchResult, DocsSearchParams, DocsSearchResult, IndexStatusResult,
};
use tako_protocol::language_server::{
    CallDirection, CallId, CallsOf, ColoredName, CompletionRow, CompletionRowDocs, EditBase,
    EditSet, FileEdits, FilePlace, FileSymbol, Fix, FunctionCall, Hint, Language, LanguageServer,
    LanguageServerCalls, LanguageServerCallsParams, LanguageServerCanRename,
    LanguageServerCanRenameParams, LanguageServerChoices, LanguageServerChoicesInARepo,
    LanguageServerChoicesInARepoParams, LanguageServerChoicesParams,
    LanguageServerChooseInARepoParams, LanguageServerChooseParams, LanguageServerColors,
    LanguageServerColorsParams, LanguageServerCompleteParams, LanguageServerCompletion,
    LanguageServerCompletionDocs, LanguageServerCompletionDocsParams, LanguageServerEditParams,
    LanguageServerFindSymbolsParams, LanguageServerFixes, LanguageServerFixesParams,
    LanguageServerFoundSymbols, LanguageServerHints, LanguageServerHintsParams,
    LanguageServerHover, LanguageServerHoverParams, LanguageServerMakeEditsParams,
    LanguageServerOpenParams, LanguageServerPlaces, LanguageServerPlacesParams,
    LanguageServerSameSymbol, LanguageServerSameSymbolParams, LanguageServerSignature,
    LanguageServerSignatureParams, LanguageServerStartParams, LanguageServerSymbols,
    LanguageServerSymbolsParams, PlaceKind, Signature, SpanEdit, TextSpan,
};
use tako_protocol::learner::{
    Area, LearnerAreaResult, LearnerClearParams, LearnerClearResult, LearnerDebtResult,
    LearnerGraphParams, LearnerGraphResult, LearnerKnowParams, LearnerMapParams, LearnerMapResult,
    LearnerReadParams, LearnerReminderResult, LearnerReplayResult, LearnerReposResult,
    LearnerStateResult, LearnerWroteParams,
};
use tako_protocol::learning_session::{
    LearningSuggestParams, LearningSuggestResult, TaskDueParams, TaskPretestParams, TaskTimeParams,
};
use tako_protocol::loop_change::{LoopChangeParams, LoopReadParams, LoopText};
use tako_protocol::loop_file::LoopList;
use tako_protocol::mcp_server::McpServerList;
use tako_protocol::meaning::ReadAgainParams;
use tako_protocol::mode::SessionSetModeResult;
use tako_protocol::model::ModelSetting;
use tako_protocol::note::{
    DeletedNote, Note, NoteCreateParams, NoteFindLinksParams, NoteFindLinksResult, NoteId,
    NoteLinkParams, NoteListFiltersResult, NoteListParams, NoteListResult, NoteSaveAnswerParams,
};
use tako_protocol::notifier::AppInFrontParams;
use tako_protocol::permission::{PermissionId, PermissionListResult};
use tako_protocol::practice::{
    PracticeAnswerParams, PracticeAnswerResult, PracticeListResult, PracticeOfferParams,
    PracticeOfferResult, PracticeOpenDrillParams, PracticeOpenDrillResult, PracticeQuickItemParams,
    PracticeQuickItemResult, PracticeSetAsideParams, PracticeSkipParams, PracticeSourceParams,
    PracticeSourceResult, PracticeStopTestParams,
};
use tako_protocol::progress::ProgressMonthResult;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::story::PullRequestReadResult;
use tako_protocol::pull_request::{
    DeleteWorktreeParams, KeepWorktreeParams, PullRequestEditParams, PullRequestEnd,
    PullRequestOpenParams, PullRequests,
};
use tako_protocol::repo_settings::{RepoSettingsList, RepoSettingsSetParams};
use tako_protocol::retro::TaskRetroParams;
use tako_protocol::rule::PermissionRuleChangeParams;
use tako_protocol::schedule::{
    CronRead, ReadCronParams, RunId, ScheduleAddParams, ScheduleAdded, ScheduleId, ScheduleList,
    ScheduleLog, ScheduleParams, ScheduleRunParams, ScheduleRuns, ScheduleSetOnParams,
    ScheduleStarted,
};
use tako_protocol::scratch::{ScratchSaveAsParams, ScratchSaveAsResult};
use tako_protocol::session::{
    SessionAddFolderResult, SessionDeleteParams, SessionDeleteResult, SessionInfo,
};
use tako_protocol::storage::{
    FileError, FileVaultCheckResult, FileVaultState, RepoBranchResult, RepoId, RepoListResult,
    SettingsGetResult, SettingsSetParams,
};
use tako_protocol::story::DiffStory;
use tako_protocol::task::{CompareId, PlanChange, TaskId};
use tako_protocol::terminal::{
    GridSize, Terminal, TerminalColors, TerminalListResult, TerminalOpenParams, TerminalStart,
};
use tako_protocol::trace::{TaskTraceParams, TaskTraceResult};
use tako_protocol::trust::{
    RepoTrust, RepoTrustFile, RepoTrustFileParams, RepoTrustSetParams, TrustPlace,
};
use tako_protocol::types::{
    ClientKind, Empty, HelloResult, SessionId, SessionListResult, SessionOpenResult, SessionState,
    SessionSummary, SessionTitle, Status, StopAllResult, TerminalId,
};
use tako_protocol::usage::UsageLogSumResult;
use tako_protocol::worktree::WorktreeWatchResult;
use tako_protocol::{
    CallError, Incoming, Listener, Notification, Outcome, PROTOCOL, Request, RpcError, Takod,
    VERSION, method,
};

use crate::fake_pull_requests::FakePullRequests;

pub const FAKE_PID: u32 = 4120;
pub const THE_ASKED_FUNCTION: CallId = CallId(1_000);

#[derive(Default)]
struct State {
    tokens_in_plain_text: bool,
    app_is_in_front: bool,
    calls: Vec<&'static str>,
    sessions: Vec<SessionSummary>,
    status: Status,
    settings: Map<String, Value>,
    settings_writes: Vec<SettingsSetParams>,
    settings_file_error: Option<FileError>,
    settings_write_error: Option<RpcError>,
    hello_error: Option<RpcError>,
    listener: Option<Listener>,
    responses: Vec<(u64, Outcome)>,
    repo_trust: HashMap<TrustPlace, RepoTrust>,
    repo_trust_files: HashMap<PathBuf, RepoTrustFile>,
    trust_writes: Vec<RepoTrustSetParams>,
    trust_error: Option<RpcError>,
    diffs: HashMap<(PathBuf, String), DiffReply>,
    pull_requests: FakePullRequests,
    replies: HashMap<&'static str, Reply>,
    servers_in_a_repo: HashMap<Language, LanguageServerChoicesInARepo>,
    meanwhile: HashMap<&'static str, Meanwhile>,
    places: HashMap<PlaceKind, Vec<FilePlace>>,
    total_places: Option<usize>,
    same_symbol: Vec<TextSpan>,
    symbols: Vec<FileSymbol>,
    found_symbols: LanguageServerFoundSymbols,
    text_searches: u64,
    completion_rows: Vec<CompletionRow>,
    completion_docs: Vec<CompletionRowDocs>,
    signature: Option<Signature>,
    fixes: Vec<Fix>,
    made_edits: Vec<SpanEdit>,
    edit_set: Option<EditSet>,
    name_to_rename: TextSpan,
    function_calls: HashMap<(Option<CallId>, CallDirection), Vec<FunctionCall>>,
    total_calls: Option<usize>,
    hints: Vec<Hint>,
    colors: Vec<ColoredName>,
    sent: Vec<(&'static str, Value)>,
    restarts: u32,
}

impl State {
    fn scratch_of(&self, session: &SessionId) -> Option<PathBuf> {
        let mut sessions = self.sessions.iter();
        let opened = sessions.find(|summary| summary.session == *session);
        opened.and_then(|summary| summary.scratch.clone())
    }

    fn session_with(&mut self, folders: &[PathBuf]) -> SessionId {
        let open = self
            .sessions
            .iter()
            .find(|summary| summary.folders == folders);
        if let Some(open) = open {
            return open.session.clone();
        }
        self.new_session_with(folders)
    }

    fn new_session_with(&mut self, folders: &[PathBuf]) -> SessionId {
        let session = SessionId(format!("opened-{}", self.sessions.len() + 1));
        let scratch = folders.is_empty().then(|| scratch_folder(&session));
        let folders = folders.iter().chain(&scratch).cloned().collect();
        let opened = SessionSummary {
            session: session.clone(),
            title: SessionTitle::default(),
            folders,
            scratch,
            state: SessionState::Done,
            waits_for: None,
            pull_requests_ended: None,
        };
        self.sessions.insert(0, opened);
        session
    }
}

fn scratch_folder(session: &SessionId) -> PathBuf {
    PathBuf::from("/Users/example/.tako/scratch").join(&session.0)
}

type Meanwhile = Box<dyn FnOnce(&FakeTakod) + Send>;

#[derive(Clone)]
enum Reply {
    Answer(Value),
    Failed(RpcError),
    TimedOut,
    Closed,
}

#[derive(Clone)]
enum DiffReply {
    Diff(FileDiff),
    Failed(RpcError),
    Closed,
}

#[derive(Default)]
pub struct FakeTakod {
    state: Mutex<State>,
}

impl FakeTakod {
    pub fn new() -> Arc<FakeTakod> {
        Arc::new(FakeTakod::default())
    }

    pub fn set_sessions(&self, sessions: Vec<SessionSummary>) {
        self.state().sessions = sessions;
    }

    pub fn set_status(&self, status: Status) {
        self.state().status = status;
    }

    pub fn set_settings_file(&self, settings: Map<String, Value>) {
        self.state().settings = settings;
    }

    pub fn break_settings_file(&self, error: Option<FileError>) {
        self.state().settings_file_error = error;
    }

    pub fn fail_next_setting_with(&self, error: RpcError) {
        self.state().settings_write_error = Some(error);
    }

    pub fn settings_writes(&self) -> Vec<SettingsSetParams> {
        self.state().settings_writes.clone()
    }

    pub fn set_repo_trust_report(&self, report: RepoTrust) {
        self.state().repo_trust.insert(report.place(), report);
    }

    pub fn set_repo_trust_file(&self, path: &Path, file: RepoTrustFile) {
        self.state()
            .repo_trust_files
            .insert(path.to_path_buf(), file);
    }

    pub fn trust_writes(&self) -> Vec<RepoTrustSetParams> {
        self.state().trust_writes.clone()
    }

    pub fn fail_next_trust_with(&self, error: RpcError) {
        self.state().trust_error = Some(error);
    }

    pub fn set_diff(&self, worktree: &Path, path: &str, diff: FileDiff) {
        self.reply_to_diff(worktree, path, DiffReply::Diff(diff));
    }

    pub fn fail_diff(&self, worktree: &Path, path: &str, error: RpcError) {
        self.reply_to_diff(worktree, path, DiffReply::Failed(error));
    }

    pub fn close_on_diff(&self, worktree: &Path, path: &str) {
        self.reply_to_diff(worktree, path, DiffReply::Closed);
    }

    fn reply_to_diff(&self, worktree: &Path, path: &str, reply: DiffReply) {
        self.state()
            .diffs
            .insert((worktree.to_path_buf(), path.to_string()), reply);
    }

    pub fn end_on_the_host(&self, worktree: PathBuf, how: PullRequestEnd) {
        self.state().pull_requests.end_on_the_host(worktree, how);
    }

    pub fn set_pull_requests(&self, state: PullRequests) {
        self.state().pull_requests.set(state);
    }

    pub fn fail_hello_with(&self, error: RpcError) {
        self.state().hello_error = Some(error);
    }

    pub fn set_reply(&self, method: &'static str, reply: impl Serialize) {
        let reply = serde_json::to_value(reply).expect("a fake reply must serialize");
        self.state().replies.insert(method, Reply::Answer(reply));
    }

    pub fn set_server_in_a_repo(&self, choices: LanguageServerChoices, accepted_files: u32) {
        let language = choices.language;
        let server = LanguageServerChoicesInARepo {
            choices: Some(choices),
            accepted_files,
        };
        self.state().servers_in_a_repo.insert(language, server);
    }

    pub fn while_it_answers(
        &self,
        method: &'static str,
        meanwhile: impl FnOnce(&FakeTakod) + Send + 'static,
    ) {
        self.state().meanwhile.insert(method, Box::new(meanwhile));
    }

    pub fn set_places(&self, kind: PlaceKind, places: Vec<FilePlace>) {
        self.state().places.insert(kind, places);
    }

    pub fn set_total_places(&self, total: usize) {
        self.state().total_places = Some(total);
    }

    pub fn set_same_symbol(&self, spans: Vec<TextSpan>) {
        self.state().same_symbol = spans;
    }

    pub fn set_completion(&self, rows: Vec<CompletionRow>, docs: Vec<CompletionRowDocs>) {
        let mut state = self.state();
        state.completion_rows = rows;
        state.completion_docs = docs;
    }

    pub fn set_signature(&self, signature: Option<Signature>) {
        self.state().signature = signature;
    }

    pub fn set_fixes(&self, fixes: Vec<Fix>) {
        self.state().fixes = fixes;
    }

    pub fn set_edit_set(&self, set: Option<EditSet>) {
        self.state().edit_set = set;
    }

    pub fn set_name_to_rename(&self, name: TextSpan) {
        self.state().name_to_rename = name;
    }

    pub fn set_calls(
        &self,
        of: Option<CallId>,
        direction: CallDirection,
        calls: Vec<FunctionCall>,
    ) {
        self.state().function_calls.insert((of, direction), calls);
    }

    pub fn set_colors(&self, colors: Vec<ColoredName>) {
        self.state().colors = colors;
    }

    pub fn set_hints(&self, hints: Vec<Hint>) {
        self.state().hints = hints;
    }

    pub fn set_total_calls(&self, total: usize) {
        self.state().total_calls = Some(total);
    }

    pub fn set_made_edits(&self, edits: Vec<SpanEdit>) {
        self.state().made_edits = edits;
    }

    pub fn set_symbols(&self, symbols: Vec<FileSymbol>) {
        self.state().symbols = symbols;
    }

    pub fn set_found_symbols(&self, found: LanguageServerFoundSymbols) {
        self.state().found_symbols = found;
    }

    pub fn keep_tokens_in_plain_text(&self) {
        self.state().tokens_in_plain_text = true;
    }

    pub fn fail_with(&self, method: &'static str, error: RpcError) {
        self.state().replies.insert(method, Reply::Failed(error));
    }

    pub fn time_out_on(&self, method: &'static str) {
        self.state().replies.insert(method, Reply::TimedOut);
    }

    pub fn answer_again(&self, method: &'static str) {
        self.state().replies.remove(method);
    }

    pub fn close_on(&self, method: &'static str) {
        self.state().replies.insert(method, Reply::Closed);
    }

    pub fn sent(&self, method: &str) -> Vec<Value> {
        self.state()
            .sent
            .iter()
            .filter(|(sent, _)| *sent == method)
            .map(|(_, params)| params.clone())
            .collect()
    }

    pub fn calls(&self) -> Vec<&'static str> {
        self.state().calls.clone()
    }

    pub fn responses(&self) -> Vec<(u64, Outcome)> {
        self.state().responses.clone()
    }

    pub fn app_is_in_front(&self) -> bool {
        self.state().app_is_in_front
    }

    pub fn is_listened_to(&self) -> bool {
        self.state().listener.is_some()
    }

    pub fn ask_app(&self, id: u64, method: &str, params: Option<Value>) {
        self.deliver(Incoming::Request(Request::new(id, method, params)));
    }

    pub fn notify_app(&self, method: &str, params: Option<Value>) {
        self.deliver(Incoming::Notification(Notification::new(method, params)));
    }

    pub fn newest_text_search(&self) -> TextSearchId {
        TextSearchId(self.state().text_searches)
    }

    pub fn find_text(&self, files: Vec<FileWithText>) {
        self.tell_text_found(TextFound {
            search: self.newest_text_search(),
            files,
            searching: Vec::new(),
            failed: Vec::new(),
            cut_short: false,
            done: true,
        });
    }

    pub fn tell_text_found(&self, found: TextFound) {
        self.notify_app(method::FILE_TEXT_FOUND, Some(json!(found)));
    }

    pub fn close(&self) {
        self.deliver(Incoming::Closed);
    }

    pub fn crash(&self) {
        self.state().restarts += 1;
        self.close();
    }

    fn deliver(&self, incoming: Incoming) {
        let listener = self.state().listener.clone();
        let listener = listener.expect("the app isn't listening to the fake takod");
        listener(incoming);
    }

    fn record(&self, method: &'static str) {
        self.state().calls.push(method);
        let meanwhile = self.state().meanwhile.remove(method);
        if let Some(meanwhile) = meanwhile {
            meanwhile(self);
        }
    }

    fn answer<R: DeserializeOwned>(
        &self,
        method: &'static str,
        params: Value,
        otherwise: impl FnOnce() -> Result<R, CallError>,
    ) -> Result<R, CallError> {
        self.record(method);
        let reply = {
            let mut state = self.state();
            state.sent.push((method, params));
            state.replies.get(method).cloned()
        };
        match reply {
            Some(Reply::Answer(reply)) => serde_json::from_value(reply).map_err(CallError::Json),
            Some(Reply::Failed(error)) => Err(CallError::Rpc(error)),
            Some(Reply::TimedOut) => Err(CallError::TimedOut(CALL_TIMEOUT)),
            Some(Reply::Closed) => Err(CallError::Closed),
            None => otherwise(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn knowledge_file(repo: &RepoId) -> PathBuf {
    PathBuf::from("/Users/example/.tako/repos")
        .join(&repo.0)
        .join("knowledge.md")
}

fn not_set(method: &str) -> CallError {
    CallError::Rpc(RpcError::not_found("reply", method))
}

fn no_language_server(path: &Path) -> CallError {
    CallError::Rpc(RpcError::not_found(
        "language server",
        &path.display().to_string(),
    ))
}

impl Takod for FakeTakod {
    fn hello(&self, _client: ClientKind) -> Result<HelloResult, CallError> {
        self.record(method::HELLO);
        let state = self.state();
        match &state.hello_error {
            Some(error) => Err(CallError::Rpc(error.clone())),
            None => Ok(HelloResult {
                protocol: PROTOCOL,
                version: VERSION.to_string(),
                pid: FAKE_PID + state.restarts,
            }),
        }
    }

    fn status(&self) -> Result<Status, CallError> {
        self.record(method::STATUS);
        Ok(self.state().status.clone())
    }

    fn list_sessions(&self) -> Result<SessionListResult, CallError> {
        self.record(method::SESSION_LIST);
        let sessions = self.state().sessions.clone();
        Ok(SessionListResult { sessions })
    }

    fn list_repos(&self) -> Result<RepoListResult, CallError> {
        self.answer(method::REPO_LIST, Value::Null, || {
            Ok(RepoListResult::default())
        })
    }

    fn check_filevault(&self) -> Result<FileVaultCheckResult, CallError> {
        self.answer(method::FILEVAULT_CHECK, Value::Null, || {
            Ok(FileVaultCheckResult {
                state: FileVaultState::On,
                warn: false,
            })
        })
    }

    fn list_arm_files(&self, params: &ArmFileListParams) -> Result<ArmFileList, CallError> {
        self.answer(method::ARM_FILE_LIST, json!(params), || {
            Ok(ArmFileList::default())
        })
    }

    fn set_arm_off(&self, params: &ArmSetOffParams) -> Result<Empty, CallError> {
        self.answer(method::ARM_FILE_SET_OFF, json!(params), || Ok(Empty {}))
    }

    fn create_definition(
        &self,
        params: &DefinitionCreateParams,
    ) -> Result<DefinitionCreated, CallError> {
        self.answer(method::DEFINITION_CREATE, json!(params), || {
            Ok(DefinitionCreated {
                path: PathBuf::from(format!("/Users/example/.tako/arms/{}.md", params.name)),
            })
        })
    }

    fn list_loops(&self, folders: Vec<PathBuf>) -> Result<LoopList, CallError> {
        self.answer(method::LOOP_LIST, json!({"folders": folders}), || {
            Ok(LoopList::default())
        })
    }

    fn read_loop(&self, params: &LoopReadParams) -> Result<LoopText, CallError> {
        self.answer(method::LOOP_READ, json!(params), || {
            Err(CallError::Rpc(RpcError::not_found("loop", &params.name)))
        })
    }

    fn change_loop(&self, params: &LoopChangeParams) -> Result<LoopText, CallError> {
        self.answer(method::LOOP_CHANGE, json!(params), || {
            Err(CallError::Rpc(RpcError::not_found("loop", &params.name)))
        })
    }

    fn index_status(&self) -> Result<IndexStatusResult, CallError> {
        self.answer(method::INDEX_STATUS, Value::Null, || {
            Ok(IndexStatusResult {
                rebuilding: false,
                roots: Vec::new(),
            })
        })
    }

    fn rebuild_index(&self) -> Result<Empty, CallError> {
        self.answer(method::INDEX_REBUILD, Value::Null, || Ok(Empty {}))
    }

    fn read_again(&self, params: &ReadAgainParams) -> Result<Empty, CallError> {
        self.answer(method::INDEX_READ_AGAIN, json!(params), || Ok(Empty {}))
    }

    fn search_code(&self, params: &CodeSearchParams) -> Result<CodeSearchResult, CallError> {
        self.answer(method::CODE_SEARCH, json!(params), || {
            Ok(CodeSearchResult::default())
        })
    }

    fn learner_read(&self, params: &LearnerReadParams) -> Result<Empty, CallError> {
        self.answer(method::LEARNER_READ, json!(params), || Ok(Empty {}))
    }

    fn learner_wrote(&self, params: &LearnerWroteParams) -> Result<Empty, CallError> {
        self.answer(method::LEARNER_WROTE, json!(params), || Ok(Empty {}))
    }

    fn learner_clear(&self, params: &LearnerClearParams) -> Result<LearnerClearResult, CallError> {
        self.answer(method::LEARNER_CLEAR, json!(params), || {
            Ok(LearnerClearResult::Right { why: None })
        })
    }

    fn learner_debt(&self) -> Result<LearnerDebtResult, CallError> {
        self.answer(method::LEARNER_DEBT, Value::Null, || {
            Ok(LearnerDebtResult::default())
        })
    }

    fn learner_area(&self, area: &Area) -> Result<LearnerAreaResult, CallError> {
        let params = json!({"area": area});
        self.answer(method::LEARNER_AREA, params, || {
            Err(not_set(method::LEARNER_AREA))
        })
    }

    fn learner_know(&self, params: &LearnerKnowParams) -> Result<Empty, CallError> {
        self.answer(method::LEARNER_KNOW, json!(params), || Ok(Empty {}))
    }

    fn learner_map(&self, params: &LearnerMapParams) -> Result<LearnerMapResult, CallError> {
        self.answer(method::LEARNER_MAP, json!(params), || {
            Err(not_set(method::LEARNER_MAP))
        })
    }

    fn learner_repos(&self) -> Result<LearnerReposResult, CallError> {
        self.answer(method::LEARNER_REPOS, Value::Null, || {
            Ok(LearnerReposResult::default())
        })
    }

    fn learner_graph(&self, params: &LearnerGraphParams) -> Result<LearnerGraphResult, CallError> {
        self.answer(method::LEARNER_GRAPH, json!(params), || {
            Ok(LearnerGraphResult::default())
        })
    }

    fn learner_replay(&self) -> Result<LearnerReplayResult, CallError> {
        self.answer(method::LEARNER_REPLAY, Value::Null, || {
            Ok(LearnerReplayResult::default())
        })
    }

    fn progress_month(&self) -> Result<ProgressMonthResult, CallError> {
        self.answer(method::PROGRESS_MONTH, Value::Null, || {
            Ok(ProgressMonthResult::default())
        })
    }

    fn learner_reminder(&self, session: &SessionId) -> Result<LearnerReminderResult, CallError> {
        let params = json!({"session": session});
        self.answer(method::LEARNER_REMINDER, params, || {
            Ok(LearnerReminderResult::default())
        })
    }

    fn learner_reminded(&self, session: &SessionId) -> Result<Empty, CallError> {
        let params = json!({"session": session});
        self.answer(method::LEARNER_REMINDED, params, || Ok(Empty {}))
    }

    fn list_notes(&self, params: &NoteListParams) -> Result<NoteListResult, CallError> {
        self.answer(method::NOTE_LIST, json!(params), || {
            Ok(NoteListResult::default())
        })
    }

    fn get_note(&self, note: &NoteId) -> Result<Note, CallError> {
        self.answer(method::NOTE_GET, json!({"note": note}), || Err(no_answer()))
    }

    fn list_note_filters(&self) -> Result<NoteListFiltersResult, CallError> {
        self.answer(method::NOTE_LIST_FILTERS, Value::Null, || {
            Ok(NoteListFiltersResult::default())
        })
    }

    fn create_note(&self, params: &NoteCreateParams) -> Result<Note, CallError> {
        self.answer(method::NOTE_CREATE, json!(params), || Err(no_answer()))
    }

    fn find_note_links(
        &self,
        params: &NoteFindLinksParams,
    ) -> Result<NoteFindLinksResult, CallError> {
        self.answer(method::NOTE_FIND_LINKS, json!(params), || {
            Ok(NoteFindLinksResult::default())
        })
    }

    fn link_note(&self, params: &NoteLinkParams) -> Result<Note, CallError> {
        self.answer(method::NOTE_LINK, json!(params), || Err(no_answer()))
    }

    fn delete_note(&self, note: &NoteId) -> Result<DeletedNote, CallError> {
        self.answer(method::NOTE_DELETE, json!({"note": note}), || {
            Err(no_answer())
        })
    }

    fn restore_note(&self, deleted: &DeletedNote) -> Result<Note, CallError> {
        self.answer(method::NOTE_RESTORE, json!(deleted), || Err(no_answer()))
    }

    fn save_answer(&self, params: &NoteSaveAnswerParams) -> Result<Note, CallError> {
        self.answer(method::NOTE_SAVE_ANSWER, json!(params), || Err(no_answer()))
    }

    fn search_docs(&self, params: &DocsSearchParams) -> Result<DocsSearchResult, CallError> {
        self.answer(method::DOCS_SEARCH, json!(params), || {
            Ok(DocsSearchResult::default())
        })
    }

    fn learner_state(&self) -> Result<LearnerStateResult, CallError> {
        self.answer(method::LEARNER_STATE, Value::Null, || {
            Ok(LearnerStateResult::default())
        })
    }

    fn learner_reset(&self) -> Result<Empty, CallError> {
        self.answer(method::LEARNER_RESET, Value::Null, || Ok(Empty {}))
    }

    fn practice_list(&self) -> Result<PracticeListResult, CallError> {
        self.answer(method::PRACTICE_LIST, Value::Null, || {
            Ok(PracticeListResult::default())
        })
    }

    fn practice_answer(
        &self,
        params: &PracticeAnswerParams,
    ) -> Result<PracticeAnswerResult, CallError> {
        self.answer(method::PRACTICE_ANSWER, json!(params), || {
            Err(CallError::Rpc(RpcError::not_found(
                "practice item",
                &params.item.name,
            )))
        })
    }

    fn practice_offer(
        &self,
        params: &PracticeOfferParams,
    ) -> Result<PracticeOfferResult, CallError> {
        self.answer(method::PRACTICE_OFFER, json!(params), || {
            Ok(PracticeOfferResult { items: 0 })
        })
    }

    fn practice_quick_item(
        &self,
        params: &PracticeQuickItemParams,
    ) -> Result<PracticeQuickItemResult, CallError> {
        self.answer(method::PRACTICE_QUICK_ITEM, json!(params), || {
            Ok(PracticeQuickItemResult { item: None })
        })
    }

    fn practice_skip(&self, params: &PracticeSkipParams) -> Result<Empty, CallError> {
        self.answer(method::PRACTICE_SKIP, json!(params), || Ok(Empty {}))
    }

    fn practice_stop_test(&self, params: &PracticeStopTestParams) -> Result<Empty, CallError> {
        self.answer(method::PRACTICE_STOP_TEST, json!(params), || Ok(Empty {}))
    }

    fn practice_set_aside(&self, params: &PracticeSetAsideParams) -> Result<Empty, CallError> {
        self.answer(method::PRACTICE_SET_ASIDE, json!(params), || Ok(Empty {}))
    }

    fn practice_source(
        &self,
        params: &PracticeSourceParams,
    ) -> Result<PracticeSourceResult, CallError> {
        self.answer(method::PRACTICE_SOURCE, json!(params), || {
            Ok(PracticeSourceResult { text: None })
        })
    }

    fn practice_open_drill(
        &self,
        params: &PracticeOpenDrillParams,
    ) -> Result<PracticeOpenDrillResult, CallError> {
        self.answer(method::PRACTICE_OPEN_DRILL, json!(params), || {
            Err(CallError::Rpc(RpcError::not_found(
                "practice item",
                &params.item.name,
            )))
        })
    }

    fn list_bots(&self) -> Result<BotList, CallError> {
        self.answer(method::BOT_LIST, Value::Null, || Ok(BotList::default()))
    }

    fn run_bot(&self, bot: &BotId) -> Result<BotStarted, CallError> {
        self.answer(method::BOT_RUN, json!({ "bot": bot }), || {
            Ok(BotStarted {
                run: SessionId("bot-run".to_string()),
            })
        })
    }

    fn send_to_bot(&self, params: &BotSendParams) -> Result<BotStarted, CallError> {
        self.answer(method::BOT_SEND, json!(params), || {
            Ok(BotStarted {
                run: SessionId("bot-run".to_string()),
            })
        })
    }

    fn allow_and_run_bot(&self, params: &BotAllowParams) -> Result<BotStarted, CallError> {
        self.answer(method::BOT_ALLOW_AND_RUN, json!(params), || {
            Ok(BotStarted {
                run: SessionId("bot-run".to_string()),
            })
        })
    }

    fn answer_bot(&self, params: &BotAnswerParams) -> Result<Empty, CallError> {
        self.answer(method::BOT_ANSWER, json!(params), || Ok(Empty {}))
    }

    fn stop_bot(&self, bot: &BotId) -> Result<Empty, CallError> {
        self.answer(method::BOT_STOP, json!({ "bot": bot }), || Ok(Empty {}))
    }

    fn set_bot_on(&self, params: &BotSetOnParams) -> Result<Empty, CallError> {
        self.answer(method::BOT_SET_ON, json!(params), || Ok(Empty {}))
    }

    fn bot_runs(&self, bot: &BotId) -> Result<BotRuns, CallError> {
        self.answer(method::BOT_RUNS, json!({ "bot": bot }), || {
            Ok(BotRuns::default())
        })
    }

    fn bot_memory(&self, params: &BotMemoryParams) -> Result<BotMemory, CallError> {
        self.answer(method::BOT_MEMORY_LIST, json!(params), || {
            Ok(BotMemory::default())
        })
    }

    fn keep_bot_fact(&self, params: &KeepFactParams) -> Result<Empty, CallError> {
        self.answer(method::BOT_MEMORY_KEEP, json!(params), || Ok(Empty {}))
    }

    fn drop_bot_fact(&self, params: &DropFactParams) -> Result<Empty, CallError> {
        self.answer(method::BOT_MEMORY_DROP, json!(params), || Ok(Empty {}))
    }

    fn undo_bot_memory(&self, params: &UndoMemoryParams) -> Result<Empty, CallError> {
        self.answer(method::BOT_MEMORY_UNDO, json!(params), || Ok(Empty {}))
    }

    fn change_bot_fact(&self, params: &ChangeFactParams) -> Result<Empty, CallError> {
        self.answer(method::BOT_MEMORY_CHANGE, json!(params), || Ok(Empty {}))
    }

    fn forget_bot_fact(&self, params: &ForgetFactParams) -> Result<Empty, CallError> {
        self.answer(method::BOT_MEMORY_FORGET, json!(params), || Ok(Empty {}))
    }

    fn add_bot(&self, params: &BotAddParams) -> Result<BotAdded, CallError> {
        self.answer(method::BOT_ADD, json!(params), || {
            Ok(BotAdded {
                bot: BotId {
                    repo: None,
                    name: params.name.clone(),
                },
            })
        })
    }

    fn save_bot(&self, params: &BotSaveParams) -> Result<BotSaved, CallError> {
        self.answer(method::BOT_SAVE, json!(params), || {
            Ok(BotSaved {
                hash: "saved".to_string(),
            })
        })
    }

    fn set_bot_face(&self, params: &BotSetFaceParams) -> Result<BotSaved, CallError> {
        self.answer(method::BOT_SET_FACE, json!(params), || {
            Ok(BotSaved {
                hash: "saved".to_string(),
            })
        })
    }

    fn delete_bot(&self, bot: &BotId) -> Result<Empty, CallError> {
        self.answer(method::BOT_DELETE, json!({ "bot": bot }), || Ok(Empty {}))
    }

    fn mcp_servers_of_bot(&self, bot: &BotId) -> Result<McpServerList, CallError> {
        self.answer(method::MCP_SERVER_LIST, json!({ "bot": bot }), || {
            Ok(McpServerList::default())
        })
    }

    fn set_secret(&self, name: &str, secret: &str) -> Result<Empty, CallError> {
        let params = json!({"name": name, "value": secret});
        self.answer(method::SECRET_SET, params, || Ok(Empty {}))
    }

    fn check_sandbox(&self) -> Result<SandboxCheck, CallError> {
        self.answer(method::SANDBOX_CHECK, Value::Null, || {
            Ok(SandboxCheck::Ready)
        })
    }

    fn list_schedules(&self) -> Result<ScheduleList, CallError> {
        self.answer(method::SCHEDULE_LIST, Value::Null, || {
            Ok(ScheduleList::default())
        })
    }

    fn list_schedule_runs(&self, params: &ScheduleParams) -> Result<ScheduleRuns, CallError> {
        self.answer(method::SCHEDULE_RUNS, json!(params), || {
            Ok(ScheduleRuns::default())
        })
    }

    fn read_schedule_log(&self, params: &ScheduleRunParams) -> Result<ScheduleLog, CallError> {
        self.answer(method::SCHEDULE_LOG, json!(params), || {
            Ok(ScheduleLog::default())
        })
    }

    fn saw_schedule_run(&self, params: &ScheduleRunParams) -> Result<Empty, CallError> {
        self.answer(method::SCHEDULE_SAW_RUN, json!(params), || Ok(Empty {}))
    }

    fn say_if_in_front(&self, params: &AppInFrontParams) -> Result<Empty, CallError> {
        self.state().app_is_in_front = params.in_front;
        Ok(Empty {})
    }

    fn run_schedule_now(&self, params: &ScheduleParams) -> Result<ScheduleStarted, CallError> {
        self.answer(method::SCHEDULE_RUN_NOW, json!(params), || {
            Ok(ScheduleStarted {
                run: RunId("2026-12-14T09-00-00Z".to_string()),
            })
        })
    }

    fn stop_schedule(&self, params: &ScheduleParams) -> Result<Empty, CallError> {
        self.answer(method::SCHEDULE_STOP, json!(params), || Ok(Empty {}))
    }

    fn set_schedule_on(&self, params: &ScheduleSetOnParams) -> Result<Empty, CallError> {
        self.answer(method::SCHEDULE_SET_ON, json!(params), || Ok(Empty {}))
    }

    fn read_cron(&self, params: &ReadCronParams) -> Result<CronRead, CallError> {
        self.answer(method::SCHEDULE_READ_CRON, json!(params), || {
            Ok(CronRead::Runs {
                when: "Mondays at 09:00".to_string(),
                next: "2026-12-21T09:00:00Z".to_string(),
            })
        })
    }

    fn add_schedule(&self, params: &ScheduleAddParams) -> Result<ScheduleAdded, CallError> {
        self.answer(method::SCHEDULE_ADD, json!(params), || {
            Ok(ScheduleAdded {
                schedule: ScheduleId {
                    repo: None,
                    name: params.name.clone(),
                },
            })
        })
    }

    fn delete_schedule(&self, params: &ScheduleParams) -> Result<Empty, CallError> {
        self.answer(method::SCHEDULE_DELETE, json!(params), || Ok(Empty {}))
    }

    fn list_repo_settings(&self) -> Result<RepoSettingsList, CallError> {
        self.answer(method::REPO_SETTINGS_LIST, Value::Null, || {
            Ok(RepoSettingsList::default())
        })
    }

    fn set_repo_setting(&self, params: &RepoSettingsSetParams) -> Result<Empty, CallError> {
        self.answer(method::REPO_SETTINGS_SET, json!(params), || Ok(Empty {}))
    }

    fn kept_rules(&self, repo: &RepoId) -> Result<KeptRules, CallError> {
        self.answer(
            method::BUSINESS_KNOWLEDGE_LIST,
            json!({"repo": repo}),
            || {
                Ok(KeptRules {
                    file: knowledge_file(repo),
                    rules: Vec::new(),
                    error: None,
                })
            },
        )
    }

    fn rule_in_a_prompt(
        &self,
        params: &RuleInAPromptParams,
    ) -> Result<RuleInAPromptResult, CallError> {
        self.answer(method::BUSINESS_KNOWLEDGE_FIND, json!(params), || {
            Ok(RuleInAPromptResult::default())
        })
    }

    fn keep_rule(&self, params: &KeepRuleParams) -> Result<KeepRuleResult, CallError> {
        self.answer(method::BUSINESS_KNOWLEDGE_KEEP, json!(params), || {
            Ok(KeepRuleResult {
                rule: params.rule.clone(),
                file: knowledge_file(&params.repo),
            })
        })
    }

    fn take_back_rule(&self, params: &KeepRuleParams) -> Result<Empty, CallError> {
        self.answer(method::BUSINESS_KNOWLEDGE_TAKE_BACK, json!(params), || {
            Ok(Empty {})
        })
    }

    fn list_activity(&self, session: &SessionId) -> Result<ActivityListResult, CallError> {
        self.answer(method::ACTIVITY_LIST, json!({"session": session}), || {
            Ok(ActivityListResult::default())
        })
    }

    fn sum_usage_log(&self, since: &str) -> Result<UsageLogSumResult, CallError> {
        self.answer(method::USAGE_LOG_SUM, json!({"since": since}), || {
            Ok(UsageLogSumResult::default())
        })
    }

    fn repo_branch(&self, folder: &Path) -> Result<RepoBranchResult, CallError> {
        self.answer(method::REPO_BRANCH, json!({"path": folder}), || {
            Ok(RepoBranchResult::default())
        })
    }

    fn find_files(&self, params: &FileFindParams) -> Result<FileFindResult, CallError> {
        self.answer(method::FILE_FIND, json!(params), || {
            Ok(FileFindResult::default())
        })
    }

    fn search_text(
        &self,
        params: &FileSearchTextParams,
    ) -> Result<FileSearchTextResult, CallError> {
        self.answer(method::FILE_SEARCH_TEXT, json!(params), || {
            let mut state = self.state();
            state.text_searches += 1;
            Ok(FileSearchTextResult {
                search: TextSearchId(state.text_searches),
            })
        })
    }

    fn open_session(&self, folders: &[PathBuf]) -> Result<SessionOpenResult, CallError> {
        self.answer(method::SESSION_OPEN, json!({"folders": folders}), || {
            let mut state = self.state();
            let session = state.session_with(folders);
            Ok(SessionOpenResult {
                scratch: state.scratch_of(&session),
                session,
                shown: true,
            })
        })
    }

    fn open_new_session(
        &self,
        folders: &[PathBuf],
        model: Option<&ModelSetting>,
    ) -> Result<SessionOpenResult, CallError> {
        let params = json!({"folders": folders, "model": model, "new": true});
        self.answer(method::SESSION_OPEN, params, || {
            let mut state = self.state();
            let session = state.new_session_with(folders);
            Ok(SessionOpenResult {
                scratch: state.scratch_of(&session),
                session,
                shown: true,
            })
        })
    }

    fn stop_all(&self) -> Result<StopAllResult, CallError> {
        self.record(method::STOP_ALL);
        Ok(StopAllResult::default())
    }

    fn quit_when_idle(&self) -> Result<Empty, CallError> {
        self.record(method::QUIT_WHEN_IDLE);
        Ok(Empty {})
    }

    fn get_settings(&self) -> Result<SettingsGetResult, CallError> {
        self.record(method::SETTINGS_GET);
        let values = Value::Object(self.state().settings.clone());
        Ok(SettingsGetResult {
            values,
            error: self.state().settings_file_error.clone(),
        })
    }

    fn set_setting(&self, params: &SettingsSetParams) -> Result<Empty, CallError> {
        self.record(method::SETTINGS_SET);
        let mut state = self.state();
        state.settings_writes.push(params.clone());
        if let Some(error) = state.settings_write_error.take() {
            return Err(CallError::Rpc(error));
        }
        put(&mut state.settings, &params.key, params.value.clone());
        Ok(Empty {})
    }

    fn get_repo_trust(&self, place: &TrustPlace) -> Result<RepoTrust, CallError> {
        self.record(method::REPO_TRUST_GET);
        self.state()
            .repo_trust
            .get(place)
            .cloned()
            .ok_or_else(|| CallError::Rpc(RpcError::not_found("repo trust", &format!("{place:?}"))))
    }

    fn get_repo_trust_file(
        &self,
        params: &RepoTrustFileParams,
    ) -> Result<RepoTrustFile, CallError> {
        self.record(method::REPO_TRUST_GET_FILE);
        let path = &params.path;
        self.state()
            .repo_trust_files
            .get(path)
            .cloned()
            .ok_or_else(|| {
                CallError::Rpc(RpcError::not_found(
                    "config file",
                    &path.display().to_string(),
                ))
            })
    }

    fn set_repo_trust(&self, place: &TrustPlace, digest: &str) -> Result<Empty, CallError> {
        self.record(method::REPO_TRUST_SET);
        let mut state = self.state();
        state.trust_writes.push(RepoTrustSetParams {
            place: place.clone(),
            digest: digest.to_string(),
        });
        match state.trust_error.take() {
            Some(error) => Err(CallError::Rpc(error)),
            None => Ok(Empty {}),
        }
    }

    fn get_session(&self, session: &SessionId) -> Result<SessionInfo, CallError> {
        self.answer(method::SESSION_GET, json!({"session": session}), || {
            Err(CallError::Rpc(RpcError::not_found("session", &session.0)))
        })
    }

    fn add_folder(
        &self,
        session: &SessionId,
        folder: &Path,
    ) -> Result<SessionAddFolderResult, CallError> {
        let params = json!({"session": session, "folder": folder});
        self.answer(method::SESSION_ADD_FOLDER, params, || {
            Ok(SessionAddFolderResult { repo: None })
        })
    }

    fn set_session_mode(
        &self,
        session: &SessionId,
        mode: PermissionMode,
    ) -> Result<SessionSetModeResult, CallError> {
        let params = json!({"session": session, "mode": mode});
        self.answer(method::SESSION_SET_MODE, params, || {
            Ok(SessionSetModeResult::default())
        })
    }

    fn set_session_model(
        &self,
        session: &SessionId,
        model: Option<ModelSetting>,
    ) -> Result<Empty, CallError> {
        let params = json!({"session": session, "model": model});
        self.answer(method::SESSION_SET_MODEL, params, || Ok(Empty {}))
    }

    fn rename_session(&self, session: &SessionId, title: &str) -> Result<Empty, CallError> {
        let params = json!({"session": session, "title": title});
        self.answer(method::SESSION_RENAME, params, || Ok(Empty {}))
    }

    fn stop_session(&self, session: &SessionId) -> Result<SessionStopResult, CallError> {
        self.answer(method::SESSION_STOP, json!({"session": session}), || {
            Ok(SessionStopResult::default())
        })
    }

    fn pull_requests(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        let params = json!({"session": session});
        self.answer(method::PULL_REQUEST_GET, params, || {
            Ok(self.state().pull_requests.get(session))
        })
    }

    fn check_ended(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        let params = json!({"session": session});
        self.answer(method::PULL_REQUEST_CHECK_ENDED, params, || {
            Ok(self.state().pull_requests.check_ended(session))
        })
    }

    fn edit_pull_requests(
        &self,
        params: &PullRequestEditParams,
    ) -> Result<PullRequests, CallError> {
        let sent = json!({"session": params.session, "change": params.change});
        self.answer(method::PULL_REQUEST_EDIT, sent, || {
            let mut state = self.state();
            Ok(state.pull_requests.edit(&params.session, &params.change))
        })
    }

    fn open_pull_requests(
        &self,
        params: &PullRequestOpenParams,
    ) -> Result<PullRequests, CallError> {
        let sent = json!({
            "session": params.session,
            "revision": params.revision,
            "passed_secrets": params.passed_secrets,
        });
        self.answer(method::PULL_REQUEST_OPEN, sent, || {
            Ok(self.state().pull_requests.open(&params.session))
        })
    }

    fn check_summary(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        let params = json!({"session": session});
        self.answer(method::PULL_REQUEST_CHECK_SUMMARY, params, || {
            Ok(self.state().pull_requests.check_summary(session))
        })
    }

    fn stop_summary_check(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        let params = json!({"session": session});
        self.answer(method::PULL_REQUEST_STOP_CHECK, params, || {
            Ok(self.state().pull_requests.stop_check(session))
        })
    }

    fn keep_worktree(&self, params: &KeepWorktreeParams) -> Result<PullRequests, CallError> {
        let sent = json!({"session": params.session, "worktree": params.worktree});
        self.answer(method::PULL_REQUEST_KEEP_WORKTREE, sent, || {
            let mut state = self.state();
            Ok(state
                .pull_requests
                .settle(&params.session, &params.worktree))
        })
    }

    fn delete_worktree(&self, params: &DeleteWorktreeParams) -> Result<PullRequests, CallError> {
        let sent = json!({"session": params.session, "discard": params.discard});
        self.answer(method::PULL_REQUEST_DELETE_WORKTREE, sent, || {
            let mut state = self.state();
            let worktree = &params.discard.worktree;
            Ok(state.pull_requests.settle(&params.session, worktree))
        })
    }

    fn check_git_host(&self, folder: &Path) -> Result<GitHostCheckResult, CallError> {
        let token_in_plain_text = self.state().tokens_in_plain_text;
        self.answer(method::GIT_HOST_CHECK, json!({"folder": folder}), || {
            Ok(GitHostCheckResult {
                host: "github.com".to_string(),
                host_type: HostType::Github,
                project: "acme/api".to_string(),
                base_remote: "origin".to_string(),
                remotes: vec!["origin".to_string()],
                cli: "gh".to_string(),
                account: Some("sam".to_string()),
                token_in_plain_text,
            })
        })
    }

    fn set_git_host(&self, params: &GitHostSetParams) -> Result<Empty, CallError> {
        let sent = json!({"folder": params.folder, "host_type": params.host_type});
        self.answer(method::GIT_HOST_SET, sent, || {
            let mut state = self.state();
            state.pull_requests.set_host(params);
            Ok(Empty {})
        })
    }

    fn change_plan(
        &self,
        session: &SessionId,
        task: &TaskId,
        change: &PlanChange,
    ) -> Result<Empty, CallError> {
        let params = json!({"session": session, "task": task, "change": change});
        self.answer(method::TASK_CHANGE_PLAN, params, || Ok(Empty {}))
    }

    fn start_task(
        &self,
        session: &SessionId,
        task: &TaskId,
        revision: u32,
    ) -> Result<Empty, CallError> {
        let params = json!({"session": session, "task": task, "revision": revision});
        self.answer(method::TASK_START, params, || Ok(Empty {}))
    }

    fn go_on(
        &self,
        session: &SessionId,
        task: &TaskId,
        words: Option<String>,
    ) -> Result<Empty, CallError> {
        let mut params = json!({"session": session, "task": task});
        if let Some(words) = words {
            params["words"] = json!(words);
        }
        self.answer(method::TASK_GO_ON, params, || Ok(Empty {}))
    }

    fn explain_back(&self, params: &TaskExplainParams) -> Result<Empty, CallError> {
        self.answer(method::TASK_EXPLAIN, json!(params), || Ok(Empty {}))
    }

    fn answer_retro(&self, params: &TaskRetroParams) -> Result<Empty, CallError> {
        self.answer(method::TASK_RETRO, json!(params), || Ok(Empty {}))
    }

    fn answer_blank(&self, params: &TaskBlankParams) -> Result<Empty, CallError> {
        self.answer(method::TASK_BLANK, json!(params), || Ok(Empty {}))
    }

    fn suggest_learning(
        &self,
        params: &LearningSuggestParams,
    ) -> Result<LearningSuggestResult, CallError> {
        self.answer(method::LEARNING_SUGGEST, json!(params), || {
            Ok(LearningSuggestResult::default())
        })
    }

    fn dismiss_learning(&self, note: &NoteId) -> Result<Empty, CallError> {
        self.answer(method::LEARNING_DISMISS, json!({ "note": note }), || {
            Ok(Empty {})
        })
    }

    fn answer_pretest(&self, params: &TaskPretestParams) -> Result<Empty, CallError> {
        self.answer(method::TASK_PRETEST, json!(params), || Ok(Empty {}))
    }

    fn answer_trace(&self, params: &TaskTraceParams) -> Result<TaskTraceResult, CallError> {
        self.answer(method::TASK_TRACE, json!(params), || {
            Ok(TaskTraceResult { is_an_answer: true })
        })
    }

    fn use_learning_time(&self, params: &TaskTimeParams) -> Result<Empty, CallError> {
        self.answer(method::TASK_TIME, json!(params), || Ok(Empty {}))
    }

    fn end_due_items(&self, params: &TaskDueParams) -> Result<Empty, CallError> {
        self.answer(method::TASK_DUE, json!(params), || Ok(Empty {}))
    }

    fn answer_guess(&self, params: &TaskAnswerParams) -> Result<Empty, CallError> {
        self.answer(method::TASK_ANSWER, json!(params), || Ok(Empty {}))
    }

    fn close_compare(
        &self,
        session: &SessionId,
        task: &TaskId,
        compare: &CompareId,
    ) -> Result<Empty, CallError> {
        let params = json!({"session": session, "task": task, "compare": compare});
        self.answer(method::TASK_CLOSE_COMPARE, params, || Ok(Empty {}))
    }

    fn delete_session(
        &self,
        params: &SessionDeleteParams,
    ) -> Result<SessionDeleteResult, CallError> {
        let params = json!(params);
        self.answer(method::SESSION_DELETE, params, || {
            Ok(SessionDeleteResult::default())
        })
    }

    fn watch_worktrees(
        &self,
        session: Option<&SessionId>,
    ) -> Result<WorktreeWatchResult, CallError> {
        let params = json!({"session": session});
        self.answer(method::WORKTREE_WATCH, params, || {
            Ok(WorktreeWatchResult::default())
        })
    }

    fn file_diff(
        &self,
        session: &SessionId,
        worktree: &Path,
        path: &str,
    ) -> Result<FileDiff, CallError> {
        let params = json!({"session": session, "worktree": worktree, "path": path});
        let key = (worktree.to_path_buf(), path.to_string());
        let reply = self.state().diffs.get(&key).cloned();
        self.answer(method::DIFF_GET, params, || match reply {
            Some(DiffReply::Diff(diff)) => Ok(diff),
            Some(DiffReply::Failed(error)) => Err(CallError::Rpc(error)),
            Some(DiffReply::Closed) => Err(CallError::Closed),
            None => Ok(FileDiff::default()),
        })
    }

    fn first_commit(&self, params: &FirstCommitParams) -> Result<FirstCommit, CallError> {
        self.answer(method::REPO_FIRST_COMMIT, json!(params), || {
            Err(CallError::Closed)
        })
    }

    fn make_a_repo(&self, params: &RepoMakeParams) -> Result<RepoMakeResult, CallError> {
        self.answer(method::REPO_MAKE, json!(params), || Err(CallError::Closed))
    }

    fn save_as_a_folder(
        &self,
        params: &ScratchSaveAsParams,
    ) -> Result<ScratchSaveAsResult, CallError> {
        self.answer(method::SCRATCH_SAVE_AS, json!(params), || {
            Ok(ScratchSaveAsResult {
                folder: params.to.clone(),
            })
        })
    }

    fn undo_in_folder(&self, params: &FolderUndoParams) -> Result<PutBack, CallError> {
        self.answer(
            method::FOLDER_UNDO,
            json!(params),
            || Ok(PutBack::default()),
        )
    }

    fn redo_in_folder(&self, params: &FolderRedoParams) -> Result<PutBack, CallError> {
        self.answer(
            method::FOLDER_REDO,
            json!(params),
            || Ok(PutBack::default()),
        )
    }

    fn read_pull_request(
        &self,
        link: &PullRequestLink,
    ) -> Result<PullRequestReadResult, CallError> {
        let params = json!({"url": link.to_string()});
        self.answer(method::PULL_REQUEST_READ, params, || {
            Ok(PullRequestReadResult {
                session: self.state().new_session_with(&[]),
            })
        })
    }

    fn read_pull_request_again(
        &self,
        session: &SessionId,
        folder: Option<PathBuf>,
    ) -> Result<Empty, CallError> {
        let params = json!({"session": session, "folder": folder});
        self.answer(method::PULL_REQUEST_READ_AGAIN, params, || Ok(Empty {}))
    }

    fn show_new_commits(&self, session: &SessionId) -> Result<Empty, CallError> {
        let params = json!({"session": session});
        self.answer(method::PULL_REQUEST_SHOW_NEW_COMMITS, params, || {
            Ok(Empty {})
        })
    }

    fn diff_story(&self, session: &SessionId) -> Result<DiffStory, CallError> {
        self.answer(method::STORY_GET, json!({"session": session}), || {
            Ok(DiffStory::default())
        })
    }

    fn list_agents(&self) -> Result<AgentListResult, CallError> {
        self.answer(method::AGENT_LIST, Value::Null, || {
            Ok(AgentListResult::default())
        })
    }

    fn agent_catalog(&self) -> Result<AgentCatalog, CallError> {
        self.answer(method::AGENT_CATALOG, Value::Null, || {
            Ok(AgentCatalog::default())
        })
    }

    fn fetch_agent(&self, agent: &str) -> Result<Empty, CallError> {
        self.answer(method::AGENT_FETCH, json!({"agent": agent}), || {
            Ok(Empty {})
        })
    }

    fn stop_fetch(&self, agent: &str) -> Result<Empty, CallError> {
        self.answer(method::AGENT_STOP_FETCH, json!({"agent": agent}), || {
            Ok(Empty {})
        })
    }

    fn arms_on_agent(&self, agent: &str) -> Result<AgentUsedByResult, CallError> {
        self.answer(method::AGENT_USED_BY, json!({"agent": agent}), || {
            Ok(AgentUsedByResult { arms: 0 })
        })
    }

    fn remove_agent(&self, agent: &str) -> Result<Empty, CallError> {
        self.answer(method::AGENT_REMOVE, json!({"agent": agent}), || {
            Ok(Empty {})
        })
    }

    fn ask_about_error(&self, params: &ErrorAskParams) -> Result<ErrorAskResult, CallError> {
        self.answer(method::ERROR_ASK, json!(params), || {
            Ok(ErrorAskResult {
                session: SessionId("error".to_string()),
                shown: true,
                removed: 0,
            })
        })
    }

    fn start_arm(&self, params: &ArmStartParams) -> Result<ArmStartResult, CallError> {
        let arm = ArmId(format!("{}-1", params.agent));
        self.answer(method::ARM_START, json!(params), || {
            Ok(ArmStartResult { arm })
        })
    }

    fn prompt_arm(&self, arm: &ArmId, prompt: &str) -> Result<Empty, CallError> {
        let params = json!({"arm": arm, "prompt": prompt});
        self.answer(method::ARM_PROMPT, params, || Ok(Empty {}))
    }

    fn cancel_arm(&self, arm: &ArmId) -> Result<Empty, CallError> {
        self.answer(method::ARM_CANCEL, json!({"arm": arm}), || Ok(Empty {}))
    }

    fn stop_arm(&self, arm: &ArmId) -> Result<Empty, CallError> {
        self.answer(method::ARM_STOP, json!({"arm": arm}), || Ok(Empty {}))
    }

    fn start_arm_again(&self, arm: &ArmId) -> Result<Empty, CallError> {
        self.answer(method::ARM_START_AGAIN, json!({"arm": arm}), || {
            Ok(Empty {})
        })
    }

    fn arm_history(&self, arm: &ArmId) -> Result<ArmHistoryResult, CallError> {
        self.answer(method::ARM_HISTORY, json!({"arm": arm}), || {
            Ok(ArmHistoryResult::default())
        })
    }

    fn list_permissions(
        &self,
        session: Option<&SessionId>,
    ) -> Result<PermissionListResult, CallError> {
        let params = match session {
            Some(session) => json!({"session": session}),
            None => json!({}),
        };
        self.answer(method::PERMISSION_LIST, params, || {
            Ok(PermissionListResult::default())
        })
    }

    fn answer_permission(
        &self,
        permission: &PermissionId,
        option: &str,
    ) -> Result<Empty, CallError> {
        let params = json!({"permission": permission, "option": option});
        self.answer(method::PERMISSION_ANSWER, params, || Ok(Empty {}))
    }

    fn add_rule(&self, change: &PermissionRuleChangeParams) -> Result<Empty, CallError> {
        self.answer(method::PERMISSION_RULE_ADD, json!(change), || Ok(Empty {}))
    }

    fn open_terminal(&self, params: &TerminalOpenParams) -> Result<Terminal, CallError> {
        self.answer(method::TERMINAL_OPEN, json!(params), || {
            let (folder, arm, title) = match &params.start {
                TerminalStart::Shell { folder } => (folder.clone(), None, "zsh"),
                TerminalStart::Arm { arm } => (PathBuf::new(), Some(arm.clone()), "Claude Code"),
                TerminalStart::SignIn { .. } => (PathBuf::new(), None, "Claude Code"),
            };
            Ok(Terminal {
                terminal: TerminalId("1".to_string()),
                session: params.session.clone(),
                folder,
                arm,
                title: title.to_string(),
                program: None,
                exit: None,
            })
        })
    }

    fn list_terminals(&self, session: &SessionId) -> Result<TerminalListResult, CallError> {
        self.answer(method::TERMINAL_LIST, json!({"session": session}), || {
            Ok(TerminalListResult {
                terminals: Vec::new(),
            })
        })
    }

    fn resize_terminal(&self, terminal: &TerminalId, size: GridSize) -> Result<Empty, CallError> {
        let params = json!({"terminal": terminal, "size": size});
        self.answer(method::TERMINAL_RESIZE, params, || Ok(Empty {}))
    }

    fn set_terminal_colors(&self, colors: &TerminalColors) -> Result<Empty, CallError> {
        self.answer(method::TERMINAL_SET_COLORS, json!(colors), || Ok(Empty {}))
    }

    fn clear_terminal(&self, terminal: &TerminalId) -> Result<Empty, CallError> {
        let params = json!({"terminal": terminal});
        self.answer(method::TERMINAL_CLEAR, params, || Ok(Empty {}))
    }

    fn close_terminal(&self, terminal: &TerminalId) -> Result<Empty, CallError> {
        let params = json!({"terminal": terminal});
        self.answer(method::TERMINAL_CLOSE, params, || Ok(Empty {}))
    }

    fn open_text(&self, params: &LanguageServerOpenParams) -> Result<LanguageServer, CallError> {
        self.answer(method::LANGUAGE_SERVER_OPEN, json!(params), || {
            Err(no_language_server(&params.path))
        })
    }

    fn edit_text(&self, params: &LanguageServerEditParams) -> Result<Empty, CallError> {
        self.answer(method::LANGUAGE_SERVER_EDIT, json!(params), || Ok(Empty {}))
    }

    fn text_saved(&self, path: &Path) -> Result<Empty, CallError> {
        self.answer(method::LANGUAGE_SERVER_SAVE, json!({"path": path}), || {
            Ok(Empty {})
        })
    }

    fn close_text(&self, path: &Path) -> Result<Empty, CallError> {
        self.answer(method::LANGUAGE_SERVER_CLOSE, json!({"path": path}), || {
            Ok(Empty {})
        })
    }

    fn find_places(
        &self,
        params: &LanguageServerPlacesParams,
    ) -> Result<LanguageServerPlaces, CallError> {
        self.answer(method::LANGUAGE_SERVER_PLACES, json!(params), || {
            let state = self.state();
            let places = state.places.get(&params.kind).cloned().unwrap_or_default();
            Ok(LanguageServerPlaces {
                version: params.version,
                total: state.total_places.unwrap_or(places.len()),
                places,
            })
        })
    }

    fn hover(&self, params: &LanguageServerHoverParams) -> Result<LanguageServerHover, CallError> {
        self.answer(method::LANGUAGE_SERVER_HOVER, json!(params), || {
            Ok(LanguageServerHover {
                version: params.version,
                text: None,
            })
        })
    }

    fn same_symbol(
        &self,
        params: &LanguageServerSameSymbolParams,
    ) -> Result<LanguageServerSameSymbol, CallError> {
        self.answer(method::LANGUAGE_SERVER_SAME_SYMBOL, json!(params), || {
            Ok(LanguageServerSameSymbol {
                version: params.version,
                spans: self.state().same_symbol.clone(),
            })
        })
    }

    fn file_symbols(
        &self,
        params: &LanguageServerSymbolsParams,
    ) -> Result<LanguageServerSymbols, CallError> {
        self.answer(method::LANGUAGE_SERVER_SYMBOLS, json!(params), || {
            Ok(LanguageServerSymbols {
                version: params.version,
                symbols: self.state().symbols.clone(),
            })
        })
    }

    fn find_symbols(
        &self,
        params: &LanguageServerFindSymbolsParams,
    ) -> Result<LanguageServerFoundSymbols, CallError> {
        self.answer(method::LANGUAGE_SERVER_FIND_SYMBOLS, json!(params), || {
            Ok(self.state().found_symbols.clone())
        })
    }

    fn complete(
        &self,
        params: &LanguageServerCompleteParams,
    ) -> Result<LanguageServerCompletion, CallError> {
        self.answer(method::LANGUAGE_SERVER_COMPLETE, json!(params), || {
            Ok(LanguageServerCompletion {
                version: params.version,
                rows: self.state().completion_rows.clone(),
            })
        })
    }

    fn completion_docs(
        &self,
        params: &LanguageServerCompletionDocsParams,
    ) -> Result<LanguageServerCompletionDocs, CallError> {
        self.answer(
            method::LANGUAGE_SERVER_COMPLETION_DOCS,
            json!(params),
            || {
                Ok(LanguageServerCompletionDocs {
                    version: params.version,
                    rows: self.state().completion_docs.clone(),
                })
            },
        )
    }

    fn find_fixes(
        &self,
        params: &LanguageServerFixesParams,
    ) -> Result<LanguageServerFixes, CallError> {
        self.answer(method::LANGUAGE_SERVER_FIXES, json!(params), || {
            Ok(LanguageServerFixes {
                version: params.version,
                fixes: self.state().fixes.clone(),
            })
        })
    }

    fn can_rename(
        &self,
        params: &LanguageServerCanRenameParams,
    ) -> Result<LanguageServerCanRename, CallError> {
        self.answer(method::LANGUAGE_SERVER_CAN_RENAME, json!(params), || {
            Ok(LanguageServerCanRename {
                version: params.version,
                name: self.state().name_to_rename,
            })
        })
    }

    fn make_edits(&self, params: &LanguageServerMakeEditsParams) -> Result<EditSet, CallError> {
        self.answer(method::LANGUAGE_SERVER_MAKE_EDITS, json!(params), || {
            if let Some(set) = &self.state().edit_set {
                return Ok(set.clone());
            }
            let file = FileEdits {
                path: params.path.clone(),
                base: EditBase::Version(params.version),
                rename_from: None,
                edits: self.state().made_edits.clone(),
            };
            let changed = (!file.edits.is_empty()).then_some(file);
            Ok(EditSet {
                files: changed.into_iter().collect(),
                new_name: None,
            })
        })
    }

    fn find_colors(
        &self,
        params: &LanguageServerColorsParams,
    ) -> Result<LanguageServerColors, CallError> {
        self.answer(method::LANGUAGE_SERVER_COLORS, json!(params), || {
            let state = self.state();
            let names = state.colors.iter();
            let in_view = names.filter(|name| params.lines.contains(name.span.start.line));
            Ok(LanguageServerColors {
                version: params.version,
                names: in_view.cloned().collect(),
            })
        })
    }

    fn predict_line(
        &self,
        params: &GhostPredictionAskParams,
    ) -> Result<GhostPrediction, CallError> {
        self.answer(method::GHOST_PREDICTION_ASK, json!(params), || {
            Ok(GhostPrediction::Nothing)
        })
    }

    fn find_hints(
        &self,
        params: &LanguageServerHintsParams,
    ) -> Result<LanguageServerHints, CallError> {
        self.answer(method::LANGUAGE_SERVER_HINTS, json!(params), || {
            let state = self.state();
            let hints = state.hints.iter();
            let in_view = hints.filter(|hint| params.lines.contains(hint.at.line));
            Ok(LanguageServerHints {
                version: params.version,
                hints: in_view.cloned().collect(),
            })
        })
    }

    fn find_calls(
        &self,
        params: &LanguageServerCallsParams,
    ) -> Result<LanguageServerCalls, CallError> {
        self.answer(method::LANGUAGE_SERVER_CALLS, json!(params), || {
            let state = self.state();
            let of = match params.of {
                CallsOf::At(_) => None,
                CallsOf::Call(THE_ASKED_FUNCTION) => None,
                CallsOf::Call(id) => Some(id),
            };
            let found = state.function_calls.get(&(of, params.direction));
            let calls = found.cloned().unwrap_or_default();
            Ok(LanguageServerCalls {
                version: params.version,
                function: state
                    .function_calls
                    .keys()
                    .any(|(known, _)| *known == of)
                    .then_some(of.unwrap_or(THE_ASKED_FUNCTION)),
                total: state.total_calls.unwrap_or(calls.len()),
                calls,
            })
        })
    }

    fn signature(
        &self,
        params: &LanguageServerSignatureParams,
    ) -> Result<LanguageServerSignature, CallError> {
        self.answer(method::LANGUAGE_SERVER_SIGNATURE, json!(params), || {
            Ok(LanguageServerSignature {
                version: params.version,
                signature: self.state().signature.clone(),
            })
        })
    }

    fn language_server_choices(
        &self,
        params: &LanguageServerChoicesParams,
    ) -> Result<LanguageServerChoices, CallError> {
        self.answer(method::LANGUAGE_SERVER_CHOICES, json!(params), || {
            Err(no_language_server(&params.path))
        })
    }

    fn choose_language_server(
        &self,
        params: &LanguageServerChooseParams,
    ) -> Result<LanguageServer, CallError> {
        self.answer(method::LANGUAGE_SERVER_CHOOSE, json!(params), || {
            Err(no_language_server(&params.path))
        })
    }

    fn language_server_choices_in_a_repo(
        &self,
        params: &LanguageServerChoicesInARepoParams,
    ) -> Result<LanguageServerChoicesInARepo, CallError> {
        self.answer(
            method::LANGUAGE_SERVER_CHOICES_IN_A_REPO,
            json!(params),
            || {
                let servers = &self.state().servers_in_a_repo;
                Ok(servers.get(&params.language).cloned().unwrap_or_default())
            },
        )
    }

    fn choose_language_server_in_a_repo(
        &self,
        params: &LanguageServerChooseInARepoParams,
    ) -> Result<Empty, CallError> {
        self.answer(
            method::LANGUAGE_SERVER_CHOOSE_IN_A_REPO,
            json!(params),
            || Ok(Empty {}),
        )
    }

    fn start_language_server(
        &self,
        params: &LanguageServerStartParams,
    ) -> Result<LanguageServer, CallError> {
        self.answer(method::LANGUAGE_SERVER_START, json!(params), || {
            Err(no_language_server(&params.worktree))
        })
    }

    fn respond(&self, id: u64, outcome: Outcome) -> Result<(), CallError> {
        self.state().responses.push((id, outcome));
        Ok(())
    }

    fn listen(&self, listener: Listener) {
        self.state().listener = Some(listener);
    }
}

fn put(settings: &mut Map<String, Value>, key: &[String], value: Value) {
    let Some((name, rest)) = key.split_first() else {
        return;
    };
    if rest.is_empty() {
        settings.insert(name.clone(), value);
        return;
    }
    let inner = settings.entry(name.clone()).or_insert(Value::Null);
    if !inner.is_object() {
        *inner = Value::Object(Map::new());
    }
    if let Some(inner) = inner.as_object_mut() {
        put(inner, rest, value);
    }
}

fn no_answer() -> CallError {
    CallError::Rpc(RpcError::invalid_request("The fake takod has no answer."))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use tako_protocol::ask::{ErrorSource, ShownError};
    use tako_protocol::storage::{ListedRepo, RepoId};
    use tako_protocol::task::{PlanChangedReason, StepId};

    use super::*;

    #[test]
    fn records_each_call_by_method() {
        let takod = FakeTakod::new();
        takod.hello(ClientKind::App).unwrap();
        takod.list_sessions().unwrap();
        takod.stop_all().unwrap();
        assert_eq!(
            takod.calls(),
            vec![method::HELLO, method::SESSION_LIST, method::STOP_ALL]
        );
    }

    #[test]
    fn a_set_hello_error_fails_the_hello() {
        let takod = FakeTakod::new();
        takod.fail_hello_with(RpcError::hello_first());
        assert!(matches!(
            takod.hello(ClientKind::App),
            Err(CallError::Rpc(_))
        ));
    }

    #[test]
    fn sends_the_reply_the_test_set_and_records_the_params() {
        let takod = FakeTakod::new();
        let reply = ArmHistoryResult {
            updates: vec![json!({"sessionUpdate": "agent_message_chunk"})],
            lost: false,
        };
        takod.set_reply(method::ARM_HISTORY, &reply);
        let arm = ArmId("claude-code-1".to_string());
        assert_eq!(takod.arm_history(&arm).unwrap(), reply);
        assert_eq!(
            takod.sent(method::ARM_HISTORY),
            [json!({"arm": "claude-code-1"})]
        );
    }

    #[test]
    fn a_call_with_no_reply_set_gets_a_plain_one() {
        let takod = FakeTakod::new();
        let session = SessionId("api".to_string());
        assert!(
            takod
                .list_permissions(Some(&session))
                .unwrap()
                .permissions
                .is_empty()
        );
        assert!(matches!(
            takod.get_session(&session),
            Err(CallError::Rpc(_))
        ));
    }

    #[test]
    fn records_the_error_you_ask_about() {
        let takod = FakeTakod::new();
        let mut params = ErrorAskParams {
            source: ErrorSource::Arm {
                arm: ArmId("codex-1".to_string()),
            },
            shown: ShownError {
                message: "The agent quit.".to_string(),
                output: "exit 9".to_string(),
                at: "2026-12-21T10:42:00+01:00".to_string(),
            },
            folder: None,
        };
        assert_eq!(takod.ask_about_error(&params).unwrap().removed, 0);
        params.folder = Some(PathBuf::from("/Users/example/repos/api"));
        takod.ask_about_error(&params).unwrap();
        let sent = takod.sent(method::ERROR_ASK);
        assert_eq!(sent[0]["source"], json!({"kind": "arm", "arm": "codex-1"}));
        assert_eq!(sent[0]["folder"], Value::Null);
        assert_eq!(sent[1]["folder"], json!("/Users/example/repos/api"));
    }

    #[test]
    fn records_what_you_change_in_a_task() {
        let takod = FakeTakod::new();
        let session = SessionId("retry".to_string());
        let task = TaskId("task-1".to_string());
        let change = PlanChange::Move {
            step: StepId("s3".to_string()),
            after: None,
        };
        takod.change_plan(&session, &task, &change).unwrap();
        takod
            .close_compare(&session, &task, &CompareId("c1".to_string()))
            .unwrap();
        takod.fail_with(
            method::TASK_START,
            RpcError::plan_changed(PlanChangedReason::Revision),
        );
        assert!(takod.start_task(&session, &task, 2).is_err());
        assert_eq!(
            takod.sent(method::TASK_CHANGE_PLAN),
            [json!({
                "session": "retry",
                "task": "task-1",
                "change": {"kind": "move", "step": "s3", "after": null},
            })]
        );
        assert_eq!(
            takod.sent(method::TASK_START),
            [json!({"session": "retry", "task": "task-1", "revision": 2})]
        );
        assert_eq!(
            takod.sent(method::TASK_CLOSE_COMPARE),
            [json!({"session": "retry", "task": "task-1", "compare": "c1"})]
        );
    }

    #[test]
    fn lists_no_repos_until_you_set_some() {
        let takod = FakeTakod::new();
        assert!(takod.list_repos().unwrap().repos.is_empty());
        let repos = RepoListResult {
            repos: vec![ListedRepo {
                repo: RepoId("github.com/acme/api".to_string()),
                folders: vec![PathBuf::from("/Users/example/repos/api")],
            }],
            ..RepoListResult::default()
        };
        takod.set_reply(method::REPO_LIST, &repos);
        assert_eq!(takod.list_repos().unwrap(), repos);
    }

    #[test]
    fn opening_the_same_folders_twice_gives_the_same_session() {
        let takod = FakeTakod::new();
        let folders = [PathBuf::from("/Users/example/repos/api")];
        let opened = takod.open_session(&folders).unwrap();
        assert_eq!(takod.open_session(&folders).unwrap(), opened);
        let sessions = takod.list_sessions().unwrap().sessions;
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session, opened.session);
    }

    #[test]
    fn a_new_session_is_never_one_you_have() {
        let takod = FakeTakod::new();
        let folders = [PathBuf::from("/Users/example/repos/api")];
        let opened = takod.open_session(&folders).unwrap();
        let new = takod.open_new_session(&folders, None).unwrap();
        assert_ne!(new.session, opened.session);
        assert_eq!(takod.list_sessions().unwrap().sessions.len(), 2);
    }

    #[test]
    fn a_session_with_no_folder_gets_a_scratch_folder() {
        let takod = FakeTakod::new();
        let opened = takod.open_new_session(&[], None).unwrap();
        let listed = takod.list_sessions().unwrap().sessions;
        assert!(opened.scratch.is_some());
        assert_eq!(listed[0].scratch, opened.scratch);
        assert_eq!(listed[0].your_folders().count(), 0);
        assert_eq!(listed[0].folders.len(), 1);
    }

    #[test]
    fn a_set_failure_fails_each_call_to_that_method() {
        let takod = FakeTakod::new();
        takod.fail_with(
            method::PERMISSION_ANSWER,
            RpcError::not_found("permission", "p1"),
        );
        let permission = PermissionId("p1".to_string());
        assert!(takod.answer_permission(&permission, "allow").is_err());
        assert!(takod.answer_permission(&permission, "allow").is_err());
    }

    #[test]
    fn hands_requests_to_the_listener() {
        let takod = FakeTakod::new();
        let (sender, received) = mpsc::channel();
        let sender = Mutex::new(sender);
        takod.listen(Arc::new(move |incoming| {
            sender.lock().unwrap().send(incoming).unwrap();
        }));
        takod.ask_app(7, method::APP_SHOW, None);
        takod.close();
        let expected = Request::new(7, method::APP_SHOW, None);
        assert_eq!(received.recv().unwrap(), Incoming::Request(expected));
        assert_eq!(received.recv().unwrap(), Incoming::Closed);
    }
}
