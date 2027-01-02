use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::activity::ActivityListResult;
use crate::agent::{AgentListResult, AgentUsedByResult, PermissionMode};
use crate::agent_catalog::AgentCatalog;
use crate::arm::{ArmHistoryResult, ArmId, ArmStartParams, ArmStartResult, SessionStopResult};
use crate::arm_file::{ArmFileList, ArmFileListParams, ArmSetOffParams};
use crate::ask::{ErrorAskParams, ErrorAskResult};
use crate::blank::TaskBlankParams;
use crate::bot::setup::{
    BotAddParams, BotAdded, BotSaveParams, BotSaved, BotSetFaceParams, ChangeFactParams,
    ForgetFactParams,
};
use crate::bot::{
    BotAllowParams, BotAnswerParams, BotId, BotList, BotMemory, BotMemoryParams, BotRuns,
    BotSendParams, BotSetOnParams, BotStarted, DropFactParams, KeepFactParams, SandboxCheck,
    UndoMemoryParams,
};
use crate::business_knowledge::{
    KeepRuleParams, KeepRuleResult, KeptRules, RuleInAPromptParams, RuleInAPromptResult,
};
use crate::client::{CallError, Client};
use crate::definition::{DefinitionCreateParams, DefinitionCreated};
use crate::diff::FileDiff;
use crate::explain::TaskExplainParams;
use crate::file::{FileFindParams, FileFindResult, FileSearchTextParams, FileSearchTextResult};
use crate::first_commit::{FirstCommit, FirstCommitParams, RepoMakeParams, RepoMakeResult};
use crate::folder::{FolderRedoParams, FolderUndoParams, PutBack};
use crate::ghost_prediction::{GhostPrediction, GhostPredictionAskParams};
use crate::git_host::{GitHostCheckResult, GitHostSetParams};
use crate::guess::TaskAnswerParams;
use crate::index::{
    CodeSearchParams, CodeSearchResult, DocsSearchParams, DocsSearchResult, IndexStatusResult,
};
use crate::language_server::{
    EditSet, LanguageServer, LanguageServerCalls, LanguageServerCallsParams,
    LanguageServerCanRename, LanguageServerCanRenameParams, LanguageServerChoices,
    LanguageServerChoicesInARepo, LanguageServerChoicesInARepoParams, LanguageServerChoicesParams,
    LanguageServerChooseInARepoParams, LanguageServerChooseParams, LanguageServerColors,
    LanguageServerColorsParams, LanguageServerCompleteParams, LanguageServerCompletion,
    LanguageServerCompletionDocs, LanguageServerCompletionDocsParams, LanguageServerEditParams,
    LanguageServerFindSymbolsParams, LanguageServerFixes, LanguageServerFixesParams,
    LanguageServerFoundSymbols, LanguageServerHints, LanguageServerHintsParams,
    LanguageServerHover, LanguageServerHoverParams, LanguageServerMakeEditsParams,
    LanguageServerOpenParams, LanguageServerPlaces, LanguageServerPlacesParams,
    LanguageServerSameSymbol, LanguageServerSameSymbolParams, LanguageServerSignature,
    LanguageServerSignatureParams, LanguageServerStartParams, LanguageServerSymbols,
    LanguageServerSymbolsParams,
};
use crate::learner::{
    Area, LearnerAreaResult, LearnerClearParams, LearnerClearResult, LearnerDebtResult,
    LearnerGraphParams, LearnerGraphResult, LearnerKnowParams, LearnerMapParams, LearnerMapResult,
    LearnerReadParams, LearnerReminderResult, LearnerReplayResult, LearnerReposResult,
    LearnerStateResult, LearnerWroteParams,
};
use crate::learning_session::{
    LearningSuggestParams, LearningSuggestResult, TaskDueParams, TaskPretestParams, TaskTimeParams,
};
use crate::loop_change::{LoopChangeParams, LoopReadParams, LoopText};
use crate::loop_file::LoopList;
use crate::mcp_server::McpServerList;
use crate::meaning::ReadAgainParams;
use crate::message::{Notification, Outcome, Request};
use crate::mode::SessionSetModeResult;
use crate::model::ModelSetting;
use crate::note::{
    DeletedNote, Note, NoteCreateParams, NoteFindLinksParams, NoteFindLinksResult, NoteId,
    NoteLinkParams, NoteListFiltersResult, NoteListParams, NoteListResult, NoteSaveAnswerParams,
};
use crate::notifier::AppInFrontParams;
use crate::permission::{PermissionId, PermissionListResult};
use crate::practice::{
    PracticeAnswerParams, PracticeAnswerResult, PracticeListResult, PracticeOfferParams,
    PracticeOfferResult, PracticeOpenDrillParams, PracticeOpenDrillResult, PracticeQuickItemParams,
    PracticeQuickItemResult, PracticeSetAsideParams, PracticeSkipParams, PracticeSourceParams,
    PracticeSourceResult, PracticeStopTestParams,
};
use crate::progress::ProgressMonthResult;
use crate::pull_request::link::PullRequestLink;
use crate::pull_request::story::PullRequestReadResult;
use crate::pull_request::{
    DeleteWorktreeParams, KeepWorktreeParams, PullRequestEditParams, PullRequestOpenParams,
    PullRequests,
};
use crate::repo_settings::{RepoSettingsList, RepoSettingsSetParams};
use crate::retro::TaskRetroParams;
use crate::rule::PermissionRuleChangeParams;
use crate::schedule::{
    CronRead, ReadCronParams, ScheduleAddParams, ScheduleAdded, ScheduleList, ScheduleLog,
    ScheduleParams, ScheduleRunParams, ScheduleRuns, ScheduleSetOnParams, ScheduleStarted,
};
use crate::scratch::{ScratchSaveAsParams, ScratchSaveAsResult};
use crate::session::{
    SessionAddFolderResult, SessionDeleteParams, SessionDeleteResult, SessionInfo,
};
use crate::storage::{
    FileVaultCheckResult, RepoBranchResult, RepoId, RepoListResult, SettingsGetResult,
    SettingsSetParams,
};
use crate::story::DiffStory;
use crate::task::{CompareId, PlanChange, TaskId};
use crate::terminal::{GridSize, Terminal, TerminalColors, TerminalListResult, TerminalOpenParams};
use crate::trace::{TaskTraceParams, TaskTraceResult};
use crate::trust::{RepoTrust, RepoTrustFile, RepoTrustFileParams, TrustPlace};
use crate::types::{
    ClientKind, Empty, HelloResult, SessionId, SessionListResult, SessionOpenResult, Status,
    StopAllResult, TerminalId,
};
use crate::usage::UsageLogSumResult;
use crate::worktree::WorktreeWatchResult;

#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Request(Request),
    Notification(Notification),
    Closed,
}

pub type Listener = Arc<dyn Fn(Incoming) + Send + Sync>;

pub trait Takod: Send + Sync {
    fn hello(&self, client: ClientKind) -> Result<HelloResult, CallError>;
    fn status(&self) -> Result<Status, CallError>;
    fn list_sessions(&self) -> Result<SessionListResult, CallError>;
    fn list_repos(&self) -> Result<RepoListResult, CallError>;
    fn check_filevault(&self) -> Result<FileVaultCheckResult, CallError>;
    fn list_arm_files(&self, params: &ArmFileListParams) -> Result<ArmFileList, CallError>;
    fn set_arm_off(&self, params: &ArmSetOffParams) -> Result<Empty, CallError>;
    fn list_loops(&self, folders: Vec<PathBuf>) -> Result<LoopList, CallError>;
    fn read_loop(&self, params: &LoopReadParams) -> Result<LoopText, CallError>;
    fn change_loop(&self, params: &LoopChangeParams) -> Result<LoopText, CallError>;
    fn create_definition(
        &self,
        params: &DefinitionCreateParams,
    ) -> Result<DefinitionCreated, CallError>;
    fn index_status(&self) -> Result<IndexStatusResult, CallError>;
    fn rebuild_index(&self) -> Result<Empty, CallError>;
    fn read_again(&self, params: &ReadAgainParams) -> Result<Empty, CallError>;
    fn search_code(&self, params: &CodeSearchParams) -> Result<CodeSearchResult, CallError>;
    fn list_activity(&self, session: &SessionId) -> Result<ActivityListResult, CallError>;
    fn learner_read(&self, params: &LearnerReadParams) -> Result<Empty, CallError>;
    fn learner_wrote(&self, params: &LearnerWroteParams) -> Result<Empty, CallError>;
    fn learner_clear(&self, params: &LearnerClearParams) -> Result<LearnerClearResult, CallError>;
    fn learner_debt(&self) -> Result<LearnerDebtResult, CallError>;
    fn learner_area(&self, area: &Area) -> Result<LearnerAreaResult, CallError>;
    fn learner_know(&self, params: &LearnerKnowParams) -> Result<Empty, CallError>;
    fn learner_map(&self, params: &LearnerMapParams) -> Result<LearnerMapResult, CallError>;
    fn learner_repos(&self) -> Result<LearnerReposResult, CallError>;
    fn learner_graph(&self, params: &LearnerGraphParams) -> Result<LearnerGraphResult, CallError>;
    fn learner_replay(&self) -> Result<LearnerReplayResult, CallError>;
    fn learner_reminder(&self, session: &SessionId) -> Result<LearnerReminderResult, CallError>;
    fn learner_reminded(&self, session: &SessionId) -> Result<Empty, CallError>;
    fn list_notes(&self, params: &NoteListParams) -> Result<NoteListResult, CallError>;
    fn get_note(&self, note: &NoteId) -> Result<Note, CallError>;
    fn list_note_filters(&self) -> Result<NoteListFiltersResult, CallError>;
    fn create_note(&self, params: &NoteCreateParams) -> Result<Note, CallError>;
    fn find_note_links(
        &self,
        params: &NoteFindLinksParams,
    ) -> Result<NoteFindLinksResult, CallError>;
    fn link_note(&self, params: &NoteLinkParams) -> Result<Note, CallError>;
    fn delete_note(&self, note: &NoteId) -> Result<DeletedNote, CallError>;
    fn restore_note(&self, deleted: &DeletedNote) -> Result<Note, CallError>;
    fn save_answer(&self, params: &NoteSaveAnswerParams) -> Result<Note, CallError>;
    fn search_docs(&self, params: &DocsSearchParams) -> Result<DocsSearchResult, CallError>;
    fn learner_state(&self) -> Result<LearnerStateResult, CallError>;
    fn progress_month(&self) -> Result<ProgressMonthResult, CallError>;
    fn learner_reset(&self) -> Result<Empty, CallError>;
    fn practice_list(&self) -> Result<PracticeListResult, CallError>;
    fn practice_answer(
        &self,
        params: &PracticeAnswerParams,
    ) -> Result<PracticeAnswerResult, CallError>;
    fn practice_offer(
        &self,
        params: &PracticeOfferParams,
    ) -> Result<PracticeOfferResult, CallError>;
    fn practice_quick_item(
        &self,
        params: &PracticeQuickItemParams,
    ) -> Result<PracticeQuickItemResult, CallError>;
    fn practice_skip(&self, params: &PracticeSkipParams) -> Result<Empty, CallError>;
    fn practice_stop_test(&self, params: &PracticeStopTestParams) -> Result<Empty, CallError>;
    fn practice_set_aside(&self, params: &PracticeSetAsideParams) -> Result<Empty, CallError>;
    fn practice_source(
        &self,
        params: &PracticeSourceParams,
    ) -> Result<PracticeSourceResult, CallError>;
    fn practice_open_drill(
        &self,
        params: &PracticeOpenDrillParams,
    ) -> Result<PracticeOpenDrillResult, CallError>;
    fn list_bots(&self) -> Result<BotList, CallError>;
    fn run_bot(&self, bot: &BotId) -> Result<BotStarted, CallError>;
    fn send_to_bot(&self, params: &BotSendParams) -> Result<BotStarted, CallError>;
    fn allow_and_run_bot(&self, params: &BotAllowParams) -> Result<BotStarted, CallError>;
    fn answer_bot(&self, params: &BotAnswerParams) -> Result<Empty, CallError>;
    fn stop_bot(&self, bot: &BotId) -> Result<Empty, CallError>;
    fn set_bot_on(&self, params: &BotSetOnParams) -> Result<Empty, CallError>;
    fn bot_runs(&self, bot: &BotId) -> Result<BotRuns, CallError>;
    fn bot_memory(&self, params: &BotMemoryParams) -> Result<BotMemory, CallError>;
    fn keep_bot_fact(&self, params: &KeepFactParams) -> Result<Empty, CallError>;
    fn drop_bot_fact(&self, params: &DropFactParams) -> Result<Empty, CallError>;
    fn undo_bot_memory(&self, params: &UndoMemoryParams) -> Result<Empty, CallError>;
    fn change_bot_fact(&self, params: &ChangeFactParams) -> Result<Empty, CallError>;
    fn forget_bot_fact(&self, params: &ForgetFactParams) -> Result<Empty, CallError>;
    fn add_bot(&self, params: &BotAddParams) -> Result<BotAdded, CallError>;
    fn save_bot(&self, params: &BotSaveParams) -> Result<BotSaved, CallError>;
    fn set_bot_face(&self, params: &BotSetFaceParams) -> Result<BotSaved, CallError>;
    fn delete_bot(&self, bot: &BotId) -> Result<Empty, CallError>;
    fn mcp_servers_of_bot(&self, bot: &BotId) -> Result<McpServerList, CallError>;
    fn set_secret(&self, name: &str, secret: &str) -> Result<Empty, CallError>;
    fn check_sandbox(&self) -> Result<SandboxCheck, CallError>;
    fn list_schedules(&self) -> Result<ScheduleList, CallError>;
    fn list_schedule_runs(&self, params: &ScheduleParams) -> Result<ScheduleRuns, CallError>;
    fn read_schedule_log(&self, params: &ScheduleRunParams) -> Result<ScheduleLog, CallError>;
    fn saw_schedule_run(&self, params: &ScheduleRunParams) -> Result<Empty, CallError>;
    fn say_if_in_front(&self, params: &AppInFrontParams) -> Result<Empty, CallError>;
    fn run_schedule_now(&self, params: &ScheduleParams) -> Result<ScheduleStarted, CallError>;
    fn stop_schedule(&self, params: &ScheduleParams) -> Result<Empty, CallError>;
    fn set_schedule_on(&self, params: &ScheduleSetOnParams) -> Result<Empty, CallError>;
    fn read_cron(&self, params: &ReadCronParams) -> Result<CronRead, CallError>;
    fn add_schedule(&self, params: &ScheduleAddParams) -> Result<ScheduleAdded, CallError>;
    fn delete_schedule(&self, params: &ScheduleParams) -> Result<Empty, CallError>;
    fn list_repo_settings(&self) -> Result<RepoSettingsList, CallError>;
    fn set_repo_setting(&self, params: &RepoSettingsSetParams) -> Result<Empty, CallError>;
    fn kept_rules(&self, repo: &RepoId) -> Result<KeptRules, CallError>;
    fn rule_in_a_prompt(
        &self,
        params: &RuleInAPromptParams,
    ) -> Result<RuleInAPromptResult, CallError>;
    fn keep_rule(&self, params: &KeepRuleParams) -> Result<KeepRuleResult, CallError>;
    fn take_back_rule(&self, params: &KeepRuleParams) -> Result<Empty, CallError>;

    fn sum_usage_log(&self, since: &str) -> Result<UsageLogSumResult, CallError>;
    fn repo_branch(&self, folder: &Path) -> Result<RepoBranchResult, CallError>;
    fn find_files(&self, params: &FileFindParams) -> Result<FileFindResult, CallError>;
    fn search_text(&self, params: &FileSearchTextParams)
    -> Result<FileSearchTextResult, CallError>;
    fn open_session(&self, folders: &[PathBuf]) -> Result<SessionOpenResult, CallError>;
    fn open_new_session(
        &self,
        folders: &[PathBuf],
        model: Option<&ModelSetting>,
    ) -> Result<SessionOpenResult, CallError>;
    fn stop_all(&self) -> Result<StopAllResult, CallError>;
    fn quit_when_idle(&self) -> Result<Empty, CallError>;
    fn get_settings(&self) -> Result<SettingsGetResult, CallError>;
    fn set_setting(&self, params: &SettingsSetParams) -> Result<Empty, CallError>;
    fn get_repo_trust(&self, place: &TrustPlace) -> Result<RepoTrust, CallError>;
    fn get_repo_trust_file(&self, params: &RepoTrustFileParams)
    -> Result<RepoTrustFile, CallError>;
    fn set_repo_trust(&self, place: &TrustPlace, digest: &str) -> Result<Empty, CallError>;
    fn get_session(&self, session: &SessionId) -> Result<SessionInfo, CallError>;
    fn add_folder(
        &self,
        session: &SessionId,
        folder: &Path,
    ) -> Result<SessionAddFolderResult, CallError>;
    fn set_session_mode(
        &self,
        session: &SessionId,
        mode: PermissionMode,
    ) -> Result<SessionSetModeResult, CallError>;
    fn set_session_model(
        &self,
        session: &SessionId,
        model: Option<ModelSetting>,
    ) -> Result<Empty, CallError>;
    fn rename_session(&self, session: &SessionId, title: &str) -> Result<Empty, CallError>;
    fn stop_session(&self, session: &SessionId) -> Result<SessionStopResult, CallError>;
    fn change_plan(
        &self,
        session: &SessionId,
        task: &TaskId,
        change: &PlanChange,
    ) -> Result<Empty, CallError>;
    fn start_task(
        &self,
        session: &SessionId,
        task: &TaskId,
        revision: u32,
    ) -> Result<Empty, CallError>;
    fn go_on(
        &self,
        session: &SessionId,
        task: &TaskId,
        words: Option<String>,
    ) -> Result<Empty, CallError>;
    fn answer_guess(&self, params: &TaskAnswerParams) -> Result<Empty, CallError>;
    fn explain_back(&self, params: &TaskExplainParams) -> Result<Empty, CallError>;
    fn answer_retro(&self, params: &TaskRetroParams) -> Result<Empty, CallError>;
    fn answer_blank(&self, params: &TaskBlankParams) -> Result<Empty, CallError>;
    fn suggest_learning(
        &self,
        params: &LearningSuggestParams,
    ) -> Result<LearningSuggestResult, CallError>;
    fn dismiss_learning(&self, note: &NoteId) -> Result<Empty, CallError>;
    fn answer_pretest(&self, params: &TaskPretestParams) -> Result<Empty, CallError>;
    fn answer_trace(&self, params: &TaskTraceParams) -> Result<TaskTraceResult, CallError>;
    fn use_learning_time(&self, params: &TaskTimeParams) -> Result<Empty, CallError>;
    fn end_due_items(&self, params: &TaskDueParams) -> Result<Empty, CallError>;
    fn close_compare(
        &self,
        session: &SessionId,
        task: &TaskId,
        compare: &CompareId,
    ) -> Result<Empty, CallError>;
    fn delete_session(
        &self,
        params: &SessionDeleteParams,
    ) -> Result<SessionDeleteResult, CallError>;
    fn watch_worktrees(
        &self,
        session: Option<&SessionId>,
    ) -> Result<WorktreeWatchResult, CallError>;
    fn file_diff(
        &self,
        session: &SessionId,
        worktree: &Path,
        path: &str,
    ) -> Result<FileDiff, CallError>;
    fn diff_story(&self, session: &SessionId) -> Result<DiffStory, CallError>;
    fn undo_in_folder(&self, params: &FolderUndoParams) -> Result<PutBack, CallError>;
    fn first_commit(&self, params: &FirstCommitParams) -> Result<FirstCommit, CallError>;
    fn make_a_repo(&self, params: &RepoMakeParams) -> Result<RepoMakeResult, CallError>;

    fn save_as_a_folder(
        &self,
        params: &ScratchSaveAsParams,
    ) -> Result<ScratchSaveAsResult, CallError>;
    fn redo_in_folder(&self, params: &FolderRedoParams) -> Result<PutBack, CallError>;
    fn read_pull_request(&self, link: &PullRequestLink)
    -> Result<PullRequestReadResult, CallError>;
    fn read_pull_request_again(
        &self,
        session: &SessionId,
        folder: Option<PathBuf>,
    ) -> Result<Empty, CallError>;
    fn show_new_commits(&self, session: &SessionId) -> Result<Empty, CallError>;
    fn pull_requests(&self, session: &SessionId) -> Result<PullRequests, CallError>;
    fn check_ended(&self, session: &SessionId) -> Result<PullRequests, CallError>;
    fn edit_pull_requests(&self, params: &PullRequestEditParams)
    -> Result<PullRequests, CallError>;
    fn check_summary(&self, session: &SessionId) -> Result<PullRequests, CallError>;
    fn stop_summary_check(&self, session: &SessionId) -> Result<PullRequests, CallError>;
    fn keep_worktree(&self, params: &KeepWorktreeParams) -> Result<PullRequests, CallError>;
    fn delete_worktree(&self, params: &DeleteWorktreeParams) -> Result<PullRequests, CallError>;
    fn open_pull_requests(&self, params: &PullRequestOpenParams)
    -> Result<PullRequests, CallError>;
    fn check_git_host(&self, folder: &Path) -> Result<GitHostCheckResult, CallError>;
    fn set_git_host(&self, params: &GitHostSetParams) -> Result<Empty, CallError>;
    fn list_agents(&self) -> Result<AgentListResult, CallError>;
    fn agent_catalog(&self) -> Result<AgentCatalog, CallError>;
    fn fetch_agent(&self, agent: &str) -> Result<Empty, CallError>;
    fn stop_fetch(&self, agent: &str) -> Result<Empty, CallError>;
    fn arms_on_agent(&self, agent: &str) -> Result<AgentUsedByResult, CallError>;
    fn remove_agent(&self, agent: &str) -> Result<Empty, CallError>;
    fn ask_about_error(&self, params: &ErrorAskParams) -> Result<ErrorAskResult, CallError>;
    fn start_arm(&self, params: &ArmStartParams) -> Result<ArmStartResult, CallError>;
    fn prompt_arm(&self, arm: &ArmId, prompt: &str) -> Result<Empty, CallError>;
    fn cancel_arm(&self, arm: &ArmId) -> Result<Empty, CallError>;
    fn stop_arm(&self, arm: &ArmId) -> Result<Empty, CallError>;
    fn start_arm_again(&self, arm: &ArmId) -> Result<Empty, CallError>;
    fn arm_history(&self, arm: &ArmId) -> Result<ArmHistoryResult, CallError>;
    fn list_permissions(
        &self,
        session: Option<&SessionId>,
    ) -> Result<PermissionListResult, CallError>;
    fn answer_permission(
        &self,
        permission: &PermissionId,
        option: &str,
    ) -> Result<Empty, CallError>;
    fn add_rule(&self, change: &PermissionRuleChangeParams) -> Result<Empty, CallError>;
    fn open_terminal(&self, params: &TerminalOpenParams) -> Result<Terminal, CallError>;
    fn list_terminals(&self, session: &SessionId) -> Result<TerminalListResult, CallError>;
    fn resize_terminal(&self, terminal: &TerminalId, size: GridSize) -> Result<Empty, CallError>;
    fn set_terminal_colors(&self, colors: &TerminalColors) -> Result<Empty, CallError>;
    fn clear_terminal(&self, terminal: &TerminalId) -> Result<Empty, CallError>;
    fn close_terminal(&self, terminal: &TerminalId) -> Result<Empty, CallError>;
    fn open_text(&self, params: &LanguageServerOpenParams) -> Result<LanguageServer, CallError>;
    fn edit_text(&self, params: &LanguageServerEditParams) -> Result<Empty, CallError>;
    fn text_saved(&self, path: &Path) -> Result<Empty, CallError>;
    fn close_text(&self, path: &Path) -> Result<Empty, CallError>;
    fn find_places(
        &self,
        params: &LanguageServerPlacesParams,
    ) -> Result<LanguageServerPlaces, CallError>;
    fn hover(&self, params: &LanguageServerHoverParams) -> Result<LanguageServerHover, CallError>;
    fn same_symbol(
        &self,
        params: &LanguageServerSameSymbolParams,
    ) -> Result<LanguageServerSameSymbol, CallError>;
    fn file_symbols(
        &self,
        params: &LanguageServerSymbolsParams,
    ) -> Result<LanguageServerSymbols, CallError>;
    fn find_symbols(
        &self,
        params: &LanguageServerFindSymbolsParams,
    ) -> Result<LanguageServerFoundSymbols, CallError>;
    fn complete(
        &self,
        params: &LanguageServerCompleteParams,
    ) -> Result<LanguageServerCompletion, CallError>;
    fn completion_docs(
        &self,
        params: &LanguageServerCompletionDocsParams,
    ) -> Result<LanguageServerCompletionDocs, CallError>;
    fn signature(
        &self,
        params: &LanguageServerSignatureParams,
    ) -> Result<LanguageServerSignature, CallError>;
    fn find_fixes(
        &self,
        params: &LanguageServerFixesParams,
    ) -> Result<LanguageServerFixes, CallError>;
    fn can_rename(
        &self,
        params: &LanguageServerCanRenameParams,
    ) -> Result<LanguageServerCanRename, CallError>;
    fn make_edits(&self, params: &LanguageServerMakeEditsParams) -> Result<EditSet, CallError>;
    fn find_calls(
        &self,
        params: &LanguageServerCallsParams,
    ) -> Result<LanguageServerCalls, CallError>;
    fn predict_line(&self, params: &GhostPredictionAskParams)
    -> Result<GhostPrediction, CallError>;
    fn find_hints(
        &self,
        params: &LanguageServerHintsParams,
    ) -> Result<LanguageServerHints, CallError>;
    fn find_colors(
        &self,
        params: &LanguageServerColorsParams,
    ) -> Result<LanguageServerColors, CallError>;
    fn language_server_choices(
        &self,
        params: &LanguageServerChoicesParams,
    ) -> Result<LanguageServerChoices, CallError>;
    fn choose_language_server(
        &self,
        params: &LanguageServerChooseParams,
    ) -> Result<LanguageServer, CallError>;
    fn language_server_choices_in_a_repo(
        &self,
        params: &LanguageServerChoicesInARepoParams,
    ) -> Result<LanguageServerChoicesInARepo, CallError>;
    fn choose_language_server_in_a_repo(
        &self,
        params: &LanguageServerChooseInARepoParams,
    ) -> Result<Empty, CallError>;
    fn start_language_server(
        &self,
        params: &LanguageServerStartParams,
    ) -> Result<LanguageServer, CallError>;
    fn respond(&self, id: u64, outcome: Outcome) -> Result<(), CallError>;
    fn listen(&self, listener: Listener);
}

impl Takod for Client {
    fn hello(&self, client: ClientKind) -> Result<HelloResult, CallError> {
        Client::hello(self, client)
    }

    fn status(&self) -> Result<Status, CallError> {
        Client::status(self)
    }

    fn list_sessions(&self) -> Result<SessionListResult, CallError> {
        Client::list_sessions(self)
    }

    fn list_repos(&self) -> Result<RepoListResult, CallError> {
        Client::list_repos(self)
    }

    fn check_filevault(&self) -> Result<FileVaultCheckResult, CallError> {
        Client::check_filevault(self)
    }

    fn list_arm_files(&self, params: &ArmFileListParams) -> Result<ArmFileList, CallError> {
        Client::list_arm_files(self, params)
    }

    fn set_arm_off(&self, params: &ArmSetOffParams) -> Result<Empty, CallError> {
        Client::set_arm_off(self, params)
    }

    fn list_loops(&self, folders: Vec<PathBuf>) -> Result<LoopList, CallError> {
        Client::list_loops(self, folders)
    }

    fn read_loop(&self, params: &LoopReadParams) -> Result<LoopText, CallError> {
        Client::read_loop(self, params)
    }

    fn change_loop(&self, params: &LoopChangeParams) -> Result<LoopText, CallError> {
        Client::change_loop(self, params)
    }

    fn create_definition(
        &self,
        params: &DefinitionCreateParams,
    ) -> Result<DefinitionCreated, CallError> {
        Client::create_definition(self, params)
    }

    fn index_status(&self) -> Result<IndexStatusResult, CallError> {
        Client::index_status(self)
    }

    fn rebuild_index(&self) -> Result<Empty, CallError> {
        Client::rebuild_index(self)
    }

    fn read_again(&self, params: &ReadAgainParams) -> Result<Empty, CallError> {
        Client::read_again(self, params)
    }

    fn search_code(&self, params: &CodeSearchParams) -> Result<CodeSearchResult, CallError> {
        Client::search_code(self, params)
    }

    fn list_activity(&self, session: &SessionId) -> Result<ActivityListResult, CallError> {
        Client::list_activity(self, session)
    }

    fn learner_read(&self, params: &LearnerReadParams) -> Result<Empty, CallError> {
        Client::learner_read(self, params)
    }

    fn learner_wrote(&self, params: &LearnerWroteParams) -> Result<Empty, CallError> {
        Client::learner_wrote(self, params)
    }

    fn learner_clear(&self, params: &LearnerClearParams) -> Result<LearnerClearResult, CallError> {
        Client::learner_clear(self, params)
    }

    fn learner_debt(&self) -> Result<LearnerDebtResult, CallError> {
        Client::learner_debt(self)
    }

    fn learner_area(&self, area: &Area) -> Result<LearnerAreaResult, CallError> {
        Client::learner_area(self, area)
    }

    fn learner_know(&self, params: &LearnerKnowParams) -> Result<Empty, CallError> {
        Client::learner_know(self, params)
    }

    fn learner_map(&self, params: &LearnerMapParams) -> Result<LearnerMapResult, CallError> {
        Client::learner_map(self, params)
    }

    fn learner_repos(&self) -> Result<LearnerReposResult, CallError> {
        Client::learner_repos(self)
    }

    fn learner_graph(&self, params: &LearnerGraphParams) -> Result<LearnerGraphResult, CallError> {
        Client::learner_graph(self, params)
    }

    fn learner_replay(&self) -> Result<LearnerReplayResult, CallError> {
        Client::learner_replay(self)
    }

    fn progress_month(&self) -> Result<ProgressMonthResult, CallError> {
        Client::progress_month(self)
    }

    fn learner_reminder(&self, session: &SessionId) -> Result<LearnerReminderResult, CallError> {
        Client::learner_reminder(self, session)
    }

    fn learner_reminded(&self, session: &SessionId) -> Result<Empty, CallError> {
        Client::learner_reminded(self, session)
    }

    fn list_notes(&self, params: &NoteListParams) -> Result<NoteListResult, CallError> {
        Client::list_notes(self, params)
    }

    fn get_note(&self, note: &NoteId) -> Result<Note, CallError> {
        Client::get_note(self, note)
    }

    fn list_note_filters(&self) -> Result<NoteListFiltersResult, CallError> {
        Client::list_note_filters(self)
    }

    fn create_note(&self, params: &NoteCreateParams) -> Result<Note, CallError> {
        Client::create_note(self, params)
    }

    fn find_note_links(
        &self,
        params: &NoteFindLinksParams,
    ) -> Result<NoteFindLinksResult, CallError> {
        Client::find_note_links(self, params)
    }

    fn link_note(&self, params: &NoteLinkParams) -> Result<Note, CallError> {
        Client::link_note(self, params)
    }

    fn delete_note(&self, note: &NoteId) -> Result<DeletedNote, CallError> {
        Client::delete_note(self, note)
    }

    fn restore_note(&self, deleted: &DeletedNote) -> Result<Note, CallError> {
        Client::restore_note(self, deleted)
    }

    fn save_answer(&self, params: &NoteSaveAnswerParams) -> Result<Note, CallError> {
        Client::save_answer(self, params)
    }

    fn search_docs(&self, params: &DocsSearchParams) -> Result<DocsSearchResult, CallError> {
        Client::search_docs(self, params)
    }

    fn learner_state(&self) -> Result<LearnerStateResult, CallError> {
        Client::learner_state(self)
    }

    fn learner_reset(&self) -> Result<Empty, CallError> {
        Client::learner_reset(self)
    }

    fn practice_list(&self) -> Result<PracticeListResult, CallError> {
        Client::practice_list(self)
    }

    fn practice_answer(
        &self,
        params: &PracticeAnswerParams,
    ) -> Result<PracticeAnswerResult, CallError> {
        Client::practice_answer(self, params)
    }

    fn practice_offer(
        &self,
        params: &PracticeOfferParams,
    ) -> Result<PracticeOfferResult, CallError> {
        Client::practice_offer(self, params)
    }

    fn practice_quick_item(
        &self,
        params: &PracticeQuickItemParams,
    ) -> Result<PracticeQuickItemResult, CallError> {
        Client::practice_quick_item(self, params)
    }

    fn practice_skip(&self, params: &PracticeSkipParams) -> Result<Empty, CallError> {
        Client::practice_skip(self, params)
    }

    fn practice_stop_test(&self, params: &PracticeStopTestParams) -> Result<Empty, CallError> {
        Client::practice_stop_test(self, params)
    }

    fn practice_set_aside(&self, params: &PracticeSetAsideParams) -> Result<Empty, CallError> {
        Client::practice_set_aside(self, params)
    }

    fn practice_source(
        &self,
        params: &PracticeSourceParams,
    ) -> Result<PracticeSourceResult, CallError> {
        Client::practice_source(self, params)
    }

    fn practice_open_drill(
        &self,
        params: &PracticeOpenDrillParams,
    ) -> Result<PracticeOpenDrillResult, CallError> {
        Client::practice_open_drill(self, params)
    }

    fn list_bots(&self) -> Result<BotList, CallError> {
        Client::list_bots(self)
    }

    fn run_bot(&self, bot: &BotId) -> Result<BotStarted, CallError> {
        Client::run_bot(self, bot)
    }

    fn send_to_bot(&self, params: &BotSendParams) -> Result<BotStarted, CallError> {
        Client::send_to_bot(self, params)
    }

    fn allow_and_run_bot(&self, params: &BotAllowParams) -> Result<BotStarted, CallError> {
        Client::allow_and_run_bot(self, params)
    }

    fn answer_bot(&self, params: &BotAnswerParams) -> Result<Empty, CallError> {
        Client::answer_bot(self, params)
    }

    fn stop_bot(&self, bot: &BotId) -> Result<Empty, CallError> {
        Client::stop_bot(self, bot)
    }

    fn set_bot_on(&self, params: &BotSetOnParams) -> Result<Empty, CallError> {
        Client::set_bot_on(self, params)
    }

    fn bot_runs(&self, bot: &BotId) -> Result<BotRuns, CallError> {
        Client::bot_runs(self, bot)
    }

    fn bot_memory(&self, params: &BotMemoryParams) -> Result<BotMemory, CallError> {
        Client::bot_memory(self, params)
    }

    fn keep_bot_fact(&self, params: &KeepFactParams) -> Result<Empty, CallError> {
        Client::keep_bot_fact(self, params)
    }

    fn drop_bot_fact(&self, params: &DropFactParams) -> Result<Empty, CallError> {
        Client::drop_bot_fact(self, params)
    }

    fn undo_bot_memory(&self, params: &UndoMemoryParams) -> Result<Empty, CallError> {
        Client::undo_bot_memory(self, params)
    }

    fn change_bot_fact(&self, params: &ChangeFactParams) -> Result<Empty, CallError> {
        Client::change_bot_fact(self, params)
    }

    fn forget_bot_fact(&self, params: &ForgetFactParams) -> Result<Empty, CallError> {
        Client::forget_bot_fact(self, params)
    }

    fn add_bot(&self, params: &BotAddParams) -> Result<BotAdded, CallError> {
        Client::add_bot(self, params)
    }

    fn save_bot(&self, params: &BotSaveParams) -> Result<BotSaved, CallError> {
        Client::save_bot(self, params)
    }

    fn set_bot_face(&self, params: &BotSetFaceParams) -> Result<BotSaved, CallError> {
        Client::set_bot_face(self, params)
    }

    fn delete_bot(&self, bot: &BotId) -> Result<Empty, CallError> {
        Client::delete_bot(self, bot)
    }

    fn mcp_servers_of_bot(&self, bot: &BotId) -> Result<McpServerList, CallError> {
        Client::mcp_servers_of_bot(self, bot)
    }

    fn set_secret(&self, name: &str, secret: &str) -> Result<Empty, CallError> {
        Client::set_secret(self, name, secret)
    }

    fn check_sandbox(&self) -> Result<SandboxCheck, CallError> {
        Client::check_sandbox(self)
    }

    fn list_schedules(&self) -> Result<ScheduleList, CallError> {
        Client::list_schedules(self)
    }

    fn list_schedule_runs(&self, params: &ScheduleParams) -> Result<ScheduleRuns, CallError> {
        Client::list_schedule_runs(self, params)
    }

    fn read_schedule_log(&self, params: &ScheduleRunParams) -> Result<ScheduleLog, CallError> {
        Client::read_schedule_log(self, params)
    }

    fn saw_schedule_run(&self, params: &ScheduleRunParams) -> Result<Empty, CallError> {
        Client::saw_schedule_run(self, params)
    }

    fn say_if_in_front(&self, params: &AppInFrontParams) -> Result<Empty, CallError> {
        Client::say_if_in_front(self, params)
    }

    fn run_schedule_now(&self, params: &ScheduleParams) -> Result<ScheduleStarted, CallError> {
        Client::run_schedule_now(self, params)
    }

    fn stop_schedule(&self, params: &ScheduleParams) -> Result<Empty, CallError> {
        Client::stop_schedule(self, params)
    }

    fn set_schedule_on(&self, params: &ScheduleSetOnParams) -> Result<Empty, CallError> {
        Client::set_schedule_on(self, params)
    }

    fn read_cron(&self, params: &ReadCronParams) -> Result<CronRead, CallError> {
        Client::read_cron(self, params)
    }

    fn add_schedule(&self, params: &ScheduleAddParams) -> Result<ScheduleAdded, CallError> {
        Client::add_schedule(self, params)
    }

    fn delete_schedule(&self, params: &ScheduleParams) -> Result<Empty, CallError> {
        Client::delete_schedule(self, params)
    }

    fn list_repo_settings(&self) -> Result<RepoSettingsList, CallError> {
        Client::list_repo_settings(self)
    }

    fn set_repo_setting(&self, params: &RepoSettingsSetParams) -> Result<Empty, CallError> {
        Client::set_repo_setting(self, params)
    }

    fn kept_rules(&self, repo: &RepoId) -> Result<KeptRules, CallError> {
        Client::kept_rules(self, repo)
    }

    fn rule_in_a_prompt(
        &self,
        params: &RuleInAPromptParams,
    ) -> Result<RuleInAPromptResult, CallError> {
        Client::rule_in_a_prompt(self, params)
    }

    fn keep_rule(&self, params: &KeepRuleParams) -> Result<KeepRuleResult, CallError> {
        Client::keep_rule(self, params)
    }

    fn take_back_rule(&self, params: &KeepRuleParams) -> Result<Empty, CallError> {
        Client::take_back_rule(self, params)
    }

    fn sum_usage_log(&self, since: &str) -> Result<UsageLogSumResult, CallError> {
        Client::sum_usage_log(self, since)
    }

    fn repo_branch(&self, folder: &Path) -> Result<RepoBranchResult, CallError> {
        Client::repo_branch(self, folder.to_path_buf())
    }

    fn find_files(&self, params: &FileFindParams) -> Result<FileFindResult, CallError> {
        Client::find_files(self, params)
    }

    fn search_text(
        &self,
        params: &FileSearchTextParams,
    ) -> Result<FileSearchTextResult, CallError> {
        Client::search_text(self, params)
    }

    fn open_session(&self, folders: &[PathBuf]) -> Result<SessionOpenResult, CallError> {
        Client::open_session(self, folders.to_vec())
    }

    fn open_new_session(
        &self,
        folders: &[PathBuf],
        model: Option<&ModelSetting>,
    ) -> Result<SessionOpenResult, CallError> {
        Client::open_new_session(self, folders.to_vec(), model.cloned())
    }

    fn stop_all(&self) -> Result<StopAllResult, CallError> {
        Client::stop_all(self)
    }

    fn quit_when_idle(&self) -> Result<Empty, CallError> {
        Client::quit_when_idle(self)
    }

    fn get_settings(&self) -> Result<SettingsGetResult, CallError> {
        Client::get_settings(self)
    }

    fn set_setting(&self, params: &SettingsSetParams) -> Result<Empty, CallError> {
        Client::set_setting(self, params)
    }

    fn get_repo_trust(&self, place: &TrustPlace) -> Result<RepoTrust, CallError> {
        Client::get_repo_trust(self, place.clone())
    }

    fn get_repo_trust_file(
        &self,
        params: &RepoTrustFileParams,
    ) -> Result<RepoTrustFile, CallError> {
        Client::get_repo_trust_file(self, params)
    }

    fn set_repo_trust(&self, place: &TrustPlace, digest: &str) -> Result<Empty, CallError> {
        Client::set_repo_trust(self, place.clone(), digest)
    }

    fn get_session(&self, session: &SessionId) -> Result<SessionInfo, CallError> {
        Client::get_session(self, session)
    }

    fn add_folder(
        &self,
        session: &SessionId,
        folder: &Path,
    ) -> Result<SessionAddFolderResult, CallError> {
        Client::add_folder(self, session, folder.to_path_buf())
    }

    fn set_session_mode(
        &self,
        session: &SessionId,
        mode: PermissionMode,
    ) -> Result<SessionSetModeResult, CallError> {
        Client::set_session_mode(self, session, mode)
    }

    fn set_session_model(
        &self,
        session: &SessionId,
        model: Option<ModelSetting>,
    ) -> Result<Empty, CallError> {
        Client::set_session_model(self, session, model)
    }

    fn rename_session(&self, session: &SessionId, title: &str) -> Result<Empty, CallError> {
        Client::rename_session(self, session, title)
    }

    fn stop_session(&self, session: &SessionId) -> Result<SessionStopResult, CallError> {
        Client::stop_session(self, session)
    }

    fn change_plan(
        &self,
        session: &SessionId,
        task: &TaskId,
        change: &PlanChange,
    ) -> Result<Empty, CallError> {
        Client::change_plan(self, session, task, change)
    }

    fn start_task(
        &self,
        session: &SessionId,
        task: &TaskId,
        revision: u32,
    ) -> Result<Empty, CallError> {
        Client::start_task(self, session, task, revision)
    }

    fn go_on(
        &self,
        session: &SessionId,
        task: &TaskId,
        words: Option<String>,
    ) -> Result<Empty, CallError> {
        Client::go_on(self, session, task, words)
    }

    fn explain_back(&self, params: &TaskExplainParams) -> Result<Empty, CallError> {
        Client::explain_back(self, params)
    }

    fn answer_retro(&self, params: &TaskRetroParams) -> Result<Empty, CallError> {
        Client::answer_retro(self, params)
    }

    fn answer_blank(&self, params: &TaskBlankParams) -> Result<Empty, CallError> {
        Client::answer_blank(self, params)
    }

    fn suggest_learning(
        &self,
        params: &LearningSuggestParams,
    ) -> Result<LearningSuggestResult, CallError> {
        Client::suggest_learning(self, params)
    }

    fn dismiss_learning(&self, note: &NoteId) -> Result<Empty, CallError> {
        Client::dismiss_learning(self, note)
    }

    fn answer_pretest(&self, params: &TaskPretestParams) -> Result<Empty, CallError> {
        Client::answer_pretest(self, params)
    }

    fn answer_trace(&self, params: &TaskTraceParams) -> Result<TaskTraceResult, CallError> {
        Client::answer_trace(self, params)
    }

    fn use_learning_time(&self, params: &TaskTimeParams) -> Result<Empty, CallError> {
        Client::use_learning_time(self, params)
    }

    fn end_due_items(&self, params: &TaskDueParams) -> Result<Empty, CallError> {
        Client::end_due_items(self, params)
    }

    fn answer_guess(&self, params: &TaskAnswerParams) -> Result<Empty, CallError> {
        Client::answer_guess(self, params)
    }

    fn close_compare(
        &self,
        session: &SessionId,
        task: &TaskId,
        compare: &CompareId,
    ) -> Result<Empty, CallError> {
        Client::close_compare(self, session, task, compare)
    }

    fn delete_session(
        &self,
        params: &SessionDeleteParams,
    ) -> Result<SessionDeleteResult, CallError> {
        Client::delete_session(self, params)
    }

    fn watch_worktrees(
        &self,
        session: Option<&SessionId>,
    ) -> Result<WorktreeWatchResult, CallError> {
        Client::watch_worktrees(self, session)
    }

    fn file_diff(
        &self,
        session: &SessionId,
        worktree: &Path,
        path: &str,
    ) -> Result<FileDiff, CallError> {
        Client::file_diff(self, session, worktree, path)
    }

    fn read_pull_request(
        &self,
        link: &PullRequestLink,
    ) -> Result<PullRequestReadResult, CallError> {
        Client::read_pull_request(self, link)
    }

    fn read_pull_request_again(
        &self,
        session: &SessionId,
        folder: Option<PathBuf>,
    ) -> Result<Empty, CallError> {
        Client::read_pull_request_again(self, session, folder)
    }

    fn show_new_commits(&self, session: &SessionId) -> Result<Empty, CallError> {
        Client::show_new_commits(self, session)
    }

    fn diff_story(&self, session: &SessionId) -> Result<DiffStory, CallError> {
        Client::diff_story(self, session)
    }

    fn first_commit(&self, params: &FirstCommitParams) -> Result<FirstCommit, CallError> {
        Client::first_commit(self, params)
    }

    fn save_as_a_folder(
        &self,
        params: &ScratchSaveAsParams,
    ) -> Result<ScratchSaveAsResult, CallError> {
        Client::save_as_a_folder(self, params)
    }

    fn make_a_repo(&self, params: &RepoMakeParams) -> Result<RepoMakeResult, CallError> {
        Client::make_a_repo(self, params)
    }

    fn undo_in_folder(&self, params: &FolderUndoParams) -> Result<PutBack, CallError> {
        Client::undo_in_folder(self, params)
    }

    fn redo_in_folder(&self, params: &FolderRedoParams) -> Result<PutBack, CallError> {
        Client::redo_in_folder(self, params)
    }

    fn pull_requests(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        Client::pull_requests(self, session)
    }

    fn check_ended(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        Client::check_ended(self, session)
    }

    fn edit_pull_requests(
        &self,
        params: &PullRequestEditParams,
    ) -> Result<PullRequests, CallError> {
        Client::edit_pull_requests(self, params)
    }

    fn open_pull_requests(
        &self,
        params: &PullRequestOpenParams,
    ) -> Result<PullRequests, CallError> {
        Client::open_pull_requests(self, params)
    }

    fn check_summary(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        Client::check_summary(self, session)
    }

    fn stop_summary_check(&self, session: &SessionId) -> Result<PullRequests, CallError> {
        Client::stop_summary_check(self, session)
    }

    fn keep_worktree(&self, params: &KeepWorktreeParams) -> Result<PullRequests, CallError> {
        Client::keep_worktree(self, params)
    }

    fn delete_worktree(&self, params: &DeleteWorktreeParams) -> Result<PullRequests, CallError> {
        Client::delete_worktree(self, params)
    }

    fn check_git_host(&self, folder: &Path) -> Result<GitHostCheckResult, CallError> {
        Client::check_git_host(self, folder.to_path_buf())
    }

    fn set_git_host(&self, params: &GitHostSetParams) -> Result<Empty, CallError> {
        Client::set_git_host(self, params)
    }

    fn list_agents(&self) -> Result<AgentListResult, CallError> {
        Client::list_agents(self)
    }

    fn agent_catalog(&self) -> Result<AgentCatalog, CallError> {
        Client::agent_catalog(self)
    }

    fn fetch_agent(&self, agent: &str) -> Result<Empty, CallError> {
        Client::fetch_agent(self, agent)
    }

    fn stop_fetch(&self, agent: &str) -> Result<Empty, CallError> {
        Client::stop_fetch(self, agent)
    }

    fn arms_on_agent(&self, agent: &str) -> Result<AgentUsedByResult, CallError> {
        Client::arms_on_agent(self, agent)
    }

    fn remove_agent(&self, agent: &str) -> Result<Empty, CallError> {
        Client::remove_agent(self, agent)
    }

    fn ask_about_error(&self, params: &ErrorAskParams) -> Result<ErrorAskResult, CallError> {
        Client::ask_about_error(self, params)
    }

    fn start_arm(&self, params: &ArmStartParams) -> Result<ArmStartResult, CallError> {
        Client::start_arm(self, params)
    }

    fn prompt_arm(&self, arm: &ArmId, prompt: &str) -> Result<Empty, CallError> {
        Client::prompt_arm(self, arm, prompt)
    }

    fn cancel_arm(&self, arm: &ArmId) -> Result<Empty, CallError> {
        Client::cancel_arm(self, arm)
    }

    fn stop_arm(&self, arm: &ArmId) -> Result<Empty, CallError> {
        Client::stop_arm(self, arm)
    }

    fn start_arm_again(&self, arm: &ArmId) -> Result<Empty, CallError> {
        Client::start_arm_again(self, arm)
    }

    fn arm_history(&self, arm: &ArmId) -> Result<ArmHistoryResult, CallError> {
        Client::arm_history(self, arm)
    }

    fn list_permissions(
        &self,
        session: Option<&SessionId>,
    ) -> Result<PermissionListResult, CallError> {
        Client::list_permissions(self, session)
    }

    fn answer_permission(
        &self,
        permission: &PermissionId,
        option: &str,
    ) -> Result<Empty, CallError> {
        Client::answer_permission(self, permission, option)
    }

    fn add_rule(&self, change: &PermissionRuleChangeParams) -> Result<Empty, CallError> {
        Client::add_permission_rule(self, change)
    }

    fn open_terminal(&self, params: &TerminalOpenParams) -> Result<Terminal, CallError> {
        Client::open_terminal(self, params)
    }

    fn list_terminals(&self, session: &SessionId) -> Result<TerminalListResult, CallError> {
        Client::list_terminals(self, session)
    }

    fn resize_terminal(&self, terminal: &TerminalId, size: GridSize) -> Result<Empty, CallError> {
        Client::resize_terminal(self, terminal, size)
    }

    fn set_terminal_colors(&self, colors: &TerminalColors) -> Result<Empty, CallError> {
        Client::set_terminal_colors(self, colors)
    }

    fn clear_terminal(&self, terminal: &TerminalId) -> Result<Empty, CallError> {
        Client::clear_terminal(self, terminal)
    }

    fn close_terminal(&self, terminal: &TerminalId) -> Result<Empty, CallError> {
        Client::close_terminal(self, terminal)
    }

    fn open_text(&self, params: &LanguageServerOpenParams) -> Result<LanguageServer, CallError> {
        Client::open_text(self, params)
    }

    fn edit_text(&self, params: &LanguageServerEditParams) -> Result<Empty, CallError> {
        Client::edit_text(self, params)
    }

    fn text_saved(&self, path: &Path) -> Result<Empty, CallError> {
        Client::text_saved(self, path)
    }

    fn close_text(&self, path: &Path) -> Result<Empty, CallError> {
        Client::close_text(self, path)
    }

    fn find_places(
        &self,
        params: &LanguageServerPlacesParams,
    ) -> Result<LanguageServerPlaces, CallError> {
        Client::find_places(self, params)
    }

    fn hover(&self, params: &LanguageServerHoverParams) -> Result<LanguageServerHover, CallError> {
        Client::hover(self, params)
    }

    fn same_symbol(
        &self,
        params: &LanguageServerSameSymbolParams,
    ) -> Result<LanguageServerSameSymbol, CallError> {
        Client::same_symbol(self, params)
    }

    fn file_symbols(
        &self,
        params: &LanguageServerSymbolsParams,
    ) -> Result<LanguageServerSymbols, CallError> {
        Client::file_symbols(self, params)
    }

    fn find_symbols(
        &self,
        params: &LanguageServerFindSymbolsParams,
    ) -> Result<LanguageServerFoundSymbols, CallError> {
        Client::find_symbols(self, params)
    }

    fn complete(
        &self,
        params: &LanguageServerCompleteParams,
    ) -> Result<LanguageServerCompletion, CallError> {
        Client::complete(self, params)
    }

    fn completion_docs(
        &self,
        params: &LanguageServerCompletionDocsParams,
    ) -> Result<LanguageServerCompletionDocs, CallError> {
        Client::completion_docs(self, params)
    }

    fn signature(
        &self,
        params: &LanguageServerSignatureParams,
    ) -> Result<LanguageServerSignature, CallError> {
        Client::signature(self, params)
    }

    fn find_fixes(
        &self,
        params: &LanguageServerFixesParams,
    ) -> Result<LanguageServerFixes, CallError> {
        Client::find_fixes(self, params)
    }

    fn can_rename(
        &self,
        params: &LanguageServerCanRenameParams,
    ) -> Result<LanguageServerCanRename, CallError> {
        Client::can_rename(self, params)
    }

    fn make_edits(&self, params: &LanguageServerMakeEditsParams) -> Result<EditSet, CallError> {
        Client::make_edits(self, params)
    }

    fn find_calls(
        &self,
        params: &LanguageServerCallsParams,
    ) -> Result<LanguageServerCalls, CallError> {
        Client::find_calls(self, params)
    }

    fn find_colors(
        &self,
        params: &LanguageServerColorsParams,
    ) -> Result<LanguageServerColors, CallError> {
        Client::find_colors(self, params)
    }

    fn predict_line(
        &self,
        params: &GhostPredictionAskParams,
    ) -> Result<GhostPrediction, CallError> {
        Client::predict_line(self, params)
    }

    fn find_hints(
        &self,
        params: &LanguageServerHintsParams,
    ) -> Result<LanguageServerHints, CallError> {
        Client::find_hints(self, params)
    }

    fn language_server_choices(
        &self,
        params: &LanguageServerChoicesParams,
    ) -> Result<LanguageServerChoices, CallError> {
        Client::language_server_choices(self, params)
    }

    fn choose_language_server(
        &self,
        params: &LanguageServerChooseParams,
    ) -> Result<LanguageServer, CallError> {
        Client::choose_language_server(self, params)
    }

    fn language_server_choices_in_a_repo(
        &self,
        params: &LanguageServerChoicesInARepoParams,
    ) -> Result<LanguageServerChoicesInARepo, CallError> {
        Client::language_server_choices_in_a_repo(self, params)
    }

    fn choose_language_server_in_a_repo(
        &self,
        params: &LanguageServerChooseInARepoParams,
    ) -> Result<Empty, CallError> {
        Client::choose_language_server_in_a_repo(self, params)
    }

    fn start_language_server(
        &self,
        params: &LanguageServerStartParams,
    ) -> Result<LanguageServer, CallError> {
        Client::start_language_server(self, params)
    }

    fn respond(&self, id: u64, outcome: Outcome) -> Result<(), CallError> {
        Client::respond(self, id, outcome)
    }

    fn listen(&self, listener: Listener) {
        Client::listen(self, listener)
    }
}
