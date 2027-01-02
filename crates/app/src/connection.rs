mod agents;
mod bots;
mod definitions;
pub mod folder_saves;
mod in_front;
mod indexes;
mod language_servers;
mod learner;
mod learning_session;
mod notes;
mod pull_requests;
pub mod repo_settings;
mod schedules;
pub mod settings;
mod terminals;

pub use self::agents::{Catalog, note_changed_agent};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{AppContext, AsyncApp, Context, EventEmitter, Subscription, Task, WeakEntity};
use gpui_component::Theme;
use jiff::Timestamp;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tako_app::live_sessions::{LiveSession, LiveSessions};
use tako_app::terminal::{TerminalKey, TerminalLists};
use tako_app::worktrees::{CantList, WhyNot};
use tako_protocol::agent::{Agent, AgentFetching, PermissionMode};
use tako_protocol::arm::{ArmId, ArmStartParams, ArmStartResult, SessionStopResult};
use tako_protocol::ask::{ErrorAskParams, ErrorAskResult};
use tako_protocol::blank::TaskBlankParams;
use tako_protocol::diff::FileDiff;
use tako_protocol::explain::TaskExplainParams;
use tako_protocol::file::{
    FileFindParams, FileFindResult, FileSearchTextParams, FileSearchTextResult, TextFound,
};
use tako_protocol::first_commit::{FirstCommit, FirstCommitParams, RepoMakeParams, RepoMakeResult};
use tako_protocol::folder::{FolderRedoParams, FolderUndoParams, PutBack};
use tako_protocol::guess::TaskAnswerParams;
use tako_protocol::index::IndexProgress;
use tako_protocol::language_server::{
    LanguageServer, LanguageServerColorsChanged, LanguageServerHintsChanged, LanguageServerProblems,
};
use tako_protocol::mode::SessionSetModeResult;
use tako_protocol::model::ModelSetting;
use tako_protocol::notifier::{About, AppShowParams};
use tako_protocol::permission::PermissionId;
use tako_protocol::practice::{
    PracticeAnswerParams, PracticeAnswerResult, PracticeChanged, PracticeListResult,
    PracticeOfferParams, PracticeOfferResult, PracticeOpenDrillParams, PracticeOpenDrillResult,
    PracticeQuickItemParams, PracticeQuickItemResult, PracticeSetAsideParams, PracticeSkipParams,
    PracticeSourceParams, PracticeSourceResult, PracticeStopTestParams,
};
use tako_protocol::pull_request::PullRequests;
use tako_protocol::retro::TaskRetroParams;
use tako_protocol::rule::PermissionRuleChangeParams;
use tako_protocol::schedule::ScheduleRunParams;
use tako_protocol::session::{
    SessionAddFolderResult, SessionDeleteParams, SessionDeleteResult, SessionInfo,
};
use tako_protocol::storage::{ListedRepo, RepoBranchResult, RepoListResult};
use tako_protocol::story::DiffStory;
use tako_protocol::task::{CompareId, PlanChange, TaskId};
use tako_protocol::terminal::{TerminalChanged, TerminalColors, TerminalExit, TerminalExited};
use tako_protocol::trust::{
    RepoTrust, RepoTrustFile, RepoTrustFileParams, RepoTrustNotice, TrustPlace,
};
use tako_protocol::types::{
    ClientKind, Empty, HelloResult, MismatchData, RunningTerminal, SessionId, SessionStateChanged,
    SessionSummary, Status, StopAllResult, StopReason, Stopping,
};
use tako_protocol::usage::UsageLogSumResult;
use tako_protocol::worktree::WorktreeWatchResult;
use tako_protocol::{
    CallError, Incoming, Notification, Outcome, Request, RpcError, Takod, code, method,
};

use self::folder_saves::FolderSave;
use self::language_servers::LanguageServers;
pub use self::language_servers::ServerKey;
use self::settings::YourSettings;
use crate::connector::{Connector, StartError};
use crate::editor::ghost_prediction::setting as ghost_setting;
use crate::editor::language_server::completion::setting::CompletionSetting;
use crate::editor::language_server::line_details::{LineDetail, ShownDetails};
use crate::learning_session::used::LearningTime;
use crate::link_state::LinkState;
use crate::parts::repo_badge;
use crate::pull_requests::flow::PushFlow;
use crate::retry::RetryPlan;
use crate::shortcut;
use crate::trust::reports::TrustReports;

#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionEvent {
    Show { request: u64, what: AppShowParams },
    AskToRestart,
    AgentChanged(Box<Agent>),
    AgentsListed(Vec<Agent>),
    TerminalExited(TerminalKey, TerminalExit),
    LanguageServerProblems(Box<LanguageServerProblems>),
    LineDetailsChanged(LineDetail, ServerKey),
    TextFound(Box<TextFound>),
    IndexProgress(IndexProgress),
    DefinitionsChanged,
    PracticeChanged(PracticeChanged),
    LearnerChanged,
    NotesChanged,
    BotsChanged,
    SchedulesChanged,
    ScheduleOutput(ScheduleRunParams),
    PullRequestsChanged,
}

enum Attempt {
    Connected(Arc<dyn Takod>),
    GaveUp,
    NeedsApproval,
}

pub struct Connection {
    connector: Arc<dyn Connector>,
    takod: Option<Arc<dyn Takod>>,
    generation: u64,
    state: LinkState,
    sessions: Vec<SessionSummary>,
    sessions_loaded: bool,
    known_folders: RepoListResult,
    status: Status,
    mismatch: Option<MismatchData>,
    terminals_a_restart_ends: Vec<RunningTerminal>,
    stop_reason: Option<StopReason>,
    is_in_front: bool,
    restart_after_stop: bool,
    settings: YourSettings,
    your_model: Option<ModelSetting>,
    completion_setting: CompletionSetting,
    predicts_lines: bool,
    shows_inlay_hints: bool,
    shows_semantic_colors: bool,
    trust: TrustReports,
    live: LiveSessions,
    learning_time: LearningTime,
    changes_heard: u64,
    terminals: TerminalLists,
    folder_saves: BTreeMap<SessionId, FolderSave>,
    language_servers: LanguageServers,
    refuses_every_terminal: bool,
    push_flows: BTreeMap<SessionId, PushFlow>,
    refuses_every_push: bool,
    agents: Vec<Agent>,
    catalog: Catalog,
    fetches: BTreeMap<String, AgentFetching>,
    terminal_colors: Option<TerminalColors>,
    takod_crashed: bool,
    watching: Task<()>,
    loading_syntax_themes: Task<()>,
    connecting: Option<Task<()>>,
    incoming: Option<Task<()>>,
    _theme: Subscription,
}

impl EventEmitter<ConnectionEvent> for Connection {}

fn can_change_a_session(method: &str) -> bool {
    !matches!(
        method,
        method::AGENT_CATALOG_CHANGED
            | method::AGENT_FETCHING
            | method::AGENT_LIST_CHANGED
            | method::ARM_FILE_CHANGED
            | method::ARM_UPDATE
            | method::BOT_CHANGED
            | method::FILE_TEXT_FOUND
            | method::INDEX_PROGRESS
            | method::LANGUAGE_SERVER_CHANGED
            | method::LANGUAGE_SERVER_PROBLEMS
            | method::LANGUAGE_SERVER_HINTS_CHANGED
            | method::LANGUAGE_SERVER_COLORS_CHANGED
            | method::LEARNER_CHANGED
            | method::LOOP_CHANGED
            | method::NOTE_CHANGED
            | method::PRACTICE_CHANGED
            | method::SCHEDULE_CHANGED
            | method::SCHEDULE_OUTPUT
            | method::STORY_CHANGED
            | method::WORKTREE_CHANGED
    )
}

impl Connection {
    pub fn new(connector: Arc<dyn Connector>, cx: &mut Context<Connection>) -> Connection {
        let mut connection = Connection {
            connector,
            takod: None,
            generation: 0,
            state: LinkState::Connecting,
            sessions: Vec::new(),
            sessions_loaded: false,
            known_folders: RepoListResult::default(),
            status: Status::default(),
            mismatch: None,
            terminals_a_restart_ends: Vec::new(),
            stop_reason: None,
            is_in_front: false,
            restart_after_stop: false,
            settings: YourSettings::default(),
            your_model: None,
            completion_setting: CompletionSetting::default(),
            predicts_lines: ghost_setting::is_on(None),
            shows_inlay_hints: false,
            shows_semantic_colors: false,
            trust: TrustReports::default(),
            live: LiveSessions::default(),
            learning_time: LearningTime::default(),
            changes_heard: 0,
            terminals: TerminalLists::default(),
            folder_saves: BTreeMap::new(),
            language_servers: LanguageServers::default(),
            refuses_every_terminal: false,
            push_flows: BTreeMap::new(),
            refuses_every_push: false,
            agents: Vec::new(),
            catalog: Catalog::default(),
            fetches: BTreeMap::new(),
            terminal_colors: None,
            takod_crashed: false,
            watching: Task::ready(()),
            loading_syntax_themes: Task::ready(()),
            connecting: None,
            incoming: None,
            _theme: cx.observe_global::<Theme>(Connection::send_terminal_colors),
        };
        connection.connect(RetryPlan::first_connect(), cx);
        connection
    }

    pub fn state(&self) -> LinkState {
        self.state
    }

    pub fn sessions(&self) -> &[SessionSummary] {
        &self.sessions
    }

    pub fn repos(&self) -> &[ListedRepo] {
        &self.known_folders.repos
    }

    pub fn known_folders(&self) -> &RepoListResult {
        &self.known_folders
    }

    pub fn sessions_loaded(&self) -> bool {
        self.sessions_loaded
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn session(&self, id: &SessionId) -> Option<&SessionSummary> {
        self.sessions.iter().find(|summary| &summary.session == id)
    }

    pub fn session_in(&self, folder: &Path) -> Option<&SessionSummary> {
        let has_it = |summary: &&SessionSummary| summary.folders.iter().any(|own| own == folder);
        self.sessions.iter().find(has_it)
    }

    pub fn folder_for_a_task(&self, shown: Option<&SessionId>) -> Option<&Path> {
        shown
            .and_then(|session| self.session(session))
            .into_iter()
            .chain(&self.sessions)
            .find_map(|summary| summary.your_folders().next())
            .map(PathBuf::as_path)
    }

    pub fn session_to_search(&self, shown: Option<&SessionId>) -> Option<&SessionSummary> {
        let has_folders = |summary: &&SessionSummary| !summary.folders.is_empty();
        match shown {
            Some(session) => self.session(session).filter(has_folders),
            None => self.sessions.iter().find(has_folders),
        }
    }

    pub fn live_sessions(&self) -> &LiveSessions {
        &self.live
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn shows_inlay_hints(&self) -> bool {
        self.shows_inlay_hints
    }

    pub fn shown_line_details(&self) -> ShownDetails {
        ShownDetails {
            hints: self.shows_inlay_hints(),
            colors: self.shows_semantic_colors,
        }
    }

    pub fn predicts_lines(&self) -> bool {
        self.predicts_lines
    }

    pub fn completion_setting(&self) -> CompletionSetting {
        self.completion_setting
    }

    pub fn your_model(&self) -> Option<&ModelSetting> {
        self.your_model.as_ref()
    }

    pub fn load_session(
        &mut self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(), CallError>> {
        let reading = session.clone();
        self.read_the_newest(
            move |takod| {
                let info = takod.get_session(&reading)?;
                let prompts = takod.list_permissions(Some(&reading));
                let activity = takod.list_activity(&reading);
                Ok((info, prompts, activity))
            },
            move |connection, (info, prompts, activity), cx| {
                connection.follow_arm_trust(&info, cx);
                repo_badge::use_repos_of_a_session(&info, cx);
                connection.live.apply_session(info);
                if let Ok(listed) = prompts {
                    connection.live.apply_prompts(&session, listed.permissions);
                }
                if let Ok(listed) = activity {
                    connection.live.apply_activity(&session, listed.rows);
                }
            },
            cx,
        )
    }

    fn read_the_newest<R: Send + 'static>(
        &mut self,
        read: impl Fn(&dyn Takod) -> Result<R, CallError> + Clone + Send + 'static,
        apply: impl FnOnce(&mut Connection, R, &mut Context<Connection>) + 'static,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(), CallError>> {
        let generation = self.generation;
        let mut heard_before = self.changes_heard;
        let mut reading = self.call(cx, read.clone());
        cx.spawn(async move |this, cx| {
            let mut apply = Some(apply);
            loop {
                let found = reading.await?;
                let again = this.update(cx, |connection, cx| {
                    if connection.generation != generation {
                        return Err(CallError::Closed);
                    }
                    if connection.changes_heard != heard_before {
                        let again = connection.call(cx, read.clone());
                        return Ok(Some((connection.changes_heard, again)));
                    }
                    if let Some(apply) = apply.take() {
                        apply(connection, found, cx);
                        cx.notify();
                    }
                    Ok(None)
                });
                match again.unwrap_or(Err(CallError::Closed))? {
                    Some(again) => (heard_before, reading) = again,
                    None => return Ok(()),
                }
            }
        })
    }

    pub fn load_history(
        &mut self,
        arm: ArmId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(), CallError>> {
        if !self.live.start_history(&arm) {
            return Task::ready(Ok(()));
        }
        let asking = arm.clone();
        let history = self.call(cx, move |takod| takod.arm_history(&asking));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let history = history.await;
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return Err(CallError::Closed);
                }
                let loaded = match history {
                    Ok(history) => {
                        connection.live.finish_history(&arm, &history);
                        Ok(())
                    }
                    Err(error) => {
                        connection.live.drop_history(&arm);
                        Err(error)
                    }
                };
                cx.notify();
                loaded
            })
            .unwrap_or(Err(CallError::Closed))
        })
    }

    pub fn watch_worktrees(&mut self, session: Option<SessionId>, cx: &mut Context<Connection>) {
        let tries_again = session
            .as_ref()
            .is_some_and(|session| self.live.start_listing_worktrees(session));
        if tries_again {
            cx.notify();
        }
        let before = std::mem::replace(&mut self.watching, Task::ready(()));
        let generation = self.generation;
        self.watching = cx.spawn(async move |this, cx| {
            before.await;
            let watching = session.clone();
            let Ok(watching) = this.update(cx, |connection, cx| {
                connection.call(cx, move |takod| takod.watch_worktrees(watching.as_ref()))
            }) else {
                return;
            };
            let (Some(session), watched) = (session, watching.await) else {
                return;
            };
            this.update(cx, |connection, cx| {
                if connection.generation == generation {
                    connection.watched_worktrees(&session, watched, cx);
                }
            })
            .ok();
        });
    }

    fn watched_worktrees(
        &mut self,
        session: &SessionId,
        watched: Result<WorktreeWatchResult, CallError>,
        cx: &mut Context<Connection>,
    ) {
        match watched {
            Ok(watched) => self.live.list_worktrees(session, watched.worktrees),
            Err(CallError::Closed) => return,
            Err(error) => {
                let cant = CantList {
                    why: WhyNot::of(&error),
                    at: Timestamp::now(),
                };
                self.live.cant_list_worktrees(session, cant);
            }
        }
        cx.notify();
    }

    pub fn file_diff(
        &mut self,
        session: SessionId,
        worktree: PathBuf,
        path: String,
        cx: &mut Context<Connection>,
    ) -> Task<Result<FileDiff, CallError>> {
        self.call(cx, move |takod| takod.file_diff(&session, &worktree, &path))
    }

    pub fn diff_story(
        &mut self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<DiffStory, CallError>> {
        self.call(cx, move |takod| takod.diff_story(&session))
    }

    pub fn undo_in_folder(
        &mut self,
        params: FolderUndoParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<PutBack, CallError>> {
        self.call(cx, move |takod| takod.undo_in_folder(&params))
    }

    pub fn redo_in_folder(
        &mut self,
        params: FolderRedoParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<PutBack, CallError>> {
        self.call(cx, move |takod| takod.redo_in_folder(&params))
    }

    pub fn first_commit(
        &mut self,
        params: FirstCommitParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<FirstCommit, CallError>> {
        self.call(cx, move |takod| takod.first_commit(&params))
    }

    pub fn make_a_repo(
        &mut self,
        params: RepoMakeParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<RepoMakeResult, CallError>> {
        self.call(cx, move |takod| takod.make_a_repo(&params))
    }

    pub fn repo_branch(
        &mut self,
        folder: PathBuf,
        cx: &mut Context<Connection>,
    ) -> Task<Result<RepoBranchResult, CallError>> {
        self.call(cx, move |takod| takod.repo_branch(&folder))
    }

    pub fn sum_usage_log(
        &mut self,
        since: String,
        cx: &mut Context<Connection>,
    ) -> Task<Result<UsageLogSumResult, CallError>> {
        self.call(cx, move |takod| takod.sum_usage_log(&since))
    }

    pub fn find_files(
        &mut self,
        params: FileFindParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<FileFindResult, CallError>> {
        self.call(cx, move |takod| takod.find_files(&params))
    }

    pub fn search_text(
        &mut self,
        params: FileSearchTextParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<FileSearchTextResult, CallError>> {
        self.call(cx, move |takod| takod.search_text(&params))
    }

    pub fn start_arm(
        &mut self,
        params: ArmStartParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<ArmStartResult, CallError>> {
        let session = params.session.clone();
        let starting = self.call(cx, move |takod| takod.start_arm(&params));
        cx.spawn(async move |this, cx| {
            let started = starting.await?;
            this.update(cx, |connection, cx| {
                connection.live.forget_first_message(&session);
                cx.notify();
            })
            .ok();
            Ok(started)
        })
    }

    pub fn ask_about_error(
        &mut self,
        params: ErrorAskParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<ErrorAskResult, CallError>> {
        self.call(cx, move |takod| takod.ask_about_error(&params))
    }

    pub fn prompt_arm(
        &mut self,
        arm: ArmId,
        prompt: String,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.prompt_arm(&arm, &prompt))
    }

    pub fn cancel_arm(
        &mut self,
        arm: ArmId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.cancel_arm(&arm))
    }

    pub fn stop_arm(
        &mut self,
        arm: ArmId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.stop_arm(&arm))
    }

    pub fn change_plan(
        &mut self,
        session: SessionId,
        task: TaskId,
        change: PlanChange,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.change_plan(&session, &task, &change))
    }

    pub fn start_task(
        &mut self,
        session: SessionId,
        task: TaskId,
        revision: u32,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        let of = (session.clone(), task.clone());
        self.call_after_the_time(of, cx, move |takod| {
            takod.start_task(&session, &task, revision)
        })
    }

    pub fn go_on(
        &mut self,
        session: SessionId,
        task: TaskId,
        words: Option<String>,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.go_on(&session, &task, words))
    }

    pub fn explain_back(
        &mut self,
        params: TaskExplainParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        let of = (params.session.clone(), params.task.clone());
        self.call_after_the_time(of, cx, move |takod| takod.explain_back(&params))
    }

    pub fn list_practice(
        &mut self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<PracticeListResult, CallError>> {
        self.call(cx, |takod| takod.practice_list())
    }

    pub fn answer_practice(
        &mut self,
        params: PracticeAnswerParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<PracticeAnswerResult, CallError>> {
        self.call(cx, move |takod| takod.practice_answer(&params))
    }

    pub fn offer_flash_round(
        &mut self,
        params: PracticeOfferParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<PracticeOfferResult, CallError>> {
        self.call(cx, move |takod| takod.practice_offer(&params))
    }

    pub fn quick_practice_item(
        &mut self,
        params: PracticeQuickItemParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<PracticeQuickItemResult, CallError>> {
        self.call(cx, move |takod| takod.practice_quick_item(&params))
    }

    pub fn skip_practice(
        &mut self,
        params: PracticeSkipParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.practice_skip(&params))
    }

    pub fn stop_practice_test(
        &mut self,
        params: PracticeStopTestParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.practice_stop_test(&params))
    }

    pub fn set_practice_aside(
        &mut self,
        params: PracticeSetAsideParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.practice_set_aside(&params))
    }

    pub fn practice_source(
        &mut self,
        params: PracticeSourceParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<PracticeSourceResult, CallError>> {
        self.call(cx, move |takod| takod.practice_source(&params))
    }

    pub fn open_drill(
        &mut self,
        params: PracticeOpenDrillParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<PracticeOpenDrillResult, CallError>> {
        self.call(cx, move |takod| takod.practice_open_drill(&params))
    }

    pub fn answer_retro(
        &mut self,
        params: TaskRetroParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        let of = (params.session.clone(), params.task.clone());
        self.call_after_the_time(of, cx, move |takod| takod.answer_retro(&params))
    }

    pub fn answer_blank(
        &mut self,
        params: TaskBlankParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        let of = (params.session.clone(), params.task.clone());
        self.call_after_the_time(of, cx, move |takod| takod.answer_blank(&params))
    }

    pub fn answer_guess(
        &mut self,
        params: TaskAnswerParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.answer_guess(&params))
    }

    pub fn close_compare(
        &mut self,
        session: SessionId,
        task: TaskId,
        compare: CompareId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| {
            takod.close_compare(&session, &task, &compare)
        })
    }

    pub fn start_arm_again(&mut self, arm: ArmId, cx: &mut Context<Connection>) {
        if !self.live.start_again(&arm) {
            return;
        }
        cx.notify();
        let starting = arm.clone();
        let call = self.call(cx, move |takod| takod.start_arm_again(&starting));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let Err(error) = call.await else {
                return;
            };
            this.update(cx, |connection, cx| {
                if connection.generation == generation {
                    connection.live.refuse_start(&arm, &error);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn try_the_turn_again(&mut self, arm: ArmId, cx: &mut Context<Connection>) {
        self.call(cx, move |takod| takod.start_arm_again(&arm))
            .detach();
    }

    pub fn stop_session(
        &mut self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<SessionStopResult, CallError>> {
        self.call(cx, move |takod| takod.stop_session(&session))
    }

    pub fn open_session(
        &mut self,
        folder: PathBuf,
        cx: &mut Context<Connection>,
    ) -> Task<Result<SessionId, CallError>> {
        let opening = self.call(cx, move |takod| {
            takod.open_session(&[folder]).map(|opened| opened.session)
        });
        self.opened_session(opening, cx)
    }

    pub fn open_new_session(
        &mut self,
        folders: Vec<PathBuf>,
        model: Option<ModelSetting>,
        cx: &mut Context<Connection>,
    ) -> Task<Result<SessionId, CallError>> {
        let opening = self.call(cx, move |takod| {
            let opened = takod.open_new_session(&folders, model.as_ref())?;
            Ok(opened.session)
        });
        self.opened_session(opening, cx)
    }

    fn opened_session(
        &self,
        opening: Task<Result<SessionId, CallError>>,
        cx: &mut Context<Connection>,
    ) -> Task<Result<SessionId, CallError>> {
        cx.spawn(async move |this, cx| {
            let session = opening.await?;
            if let Ok(refresh) = this.update(cx, |connection, cx| connection.refresh(cx)) {
                refresh.await;
            }
            Ok(session)
        })
    }

    pub fn rename_session(
        &mut self,
        session: SessionId,
        title: String,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.rename_session(&session, &title))
    }

    pub fn delete_session(
        &mut self,
        params: SessionDeleteParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<SessionDeleteResult, CallError>> {
        let session = params.session.clone();
        let deleting = self.call(cx, move |takod| takod.delete_session(&params));
        cx.spawn(async move |this, cx| {
            let deleted = deleting.await;
            let refreshing = this.update(cx, |connection, cx| {
                if deleted.is_ok() {
                    connection.live.forget(&session);
                    connection.terminals.forget(&session);
                    connection.folder_saves.remove(&session);
                    connection.push_flows.remove(&session);
                    connection
                        .sessions
                        .retain(|summary| summary.session != session);
                }
                cx.notify();
                connection.refresh(cx)
            });
            if let Ok(refreshing) = refreshing {
                if deleted.is_ok() {
                    refreshing.detach();
                } else {
                    refreshing.await;
                }
            }
            deleted
        })
    }

    pub fn add_folder(
        &mut self,
        session: SessionId,
        folder: PathBuf,
        cx: &mut Context<Connection>,
    ) -> Task<Result<SessionAddFolderResult, CallError>> {
        self.call(cx, move |takod| takod.add_folder(&session, &folder))
    }

    pub fn answer_permission(
        &mut self,
        permission: PermissionId,
        option: String,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(), CallError>> {
        let answering = permission.clone();
        let answer = self.call(cx, move |takod| {
            takod.answer_permission(&answering, &option)
        });
        cx.spawn(async move |this, cx| match answer.await {
            Ok(_) => Ok(()),
            Err(CallError::Rpc(error)) if error.code == code::NOT_FOUND => {
                this.update(cx, |connection, cx| {
                    if connection.live.close(&permission) {
                        cx.notify();
                    }
                })
                .ok();
                Ok(())
            }
            Err(error) => Err(error),
        })
    }

    pub fn set_session_mode(
        &mut self,
        session: SessionId,
        mode: PermissionMode,
        cx: &mut Context<Connection>,
    ) -> Task<Result<SessionSetModeResult, CallError>> {
        let setting = session.clone();
        let set = self.call(cx, move |takod| takod.set_session_mode(&setting, mode));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let result = set.await?;
            this.update(cx, |connection, cx| {
                if connection.generation == generation && connection.live.set_mode(&session, mode) {
                    cx.notify();
                }
            })
            .ok();
            Ok(result)
        })
    }

    pub fn set_session_model(
        &mut self,
        session: SessionId,
        model: Option<ModelSetting>,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(), CallError>> {
        let setting = session.clone();
        let sent = model.clone();
        let set = self.call(cx, move |takod| takod.set_session_model(&setting, sent));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            set.await?;
            this.update(cx, |connection, cx| {
                if connection.generation == generation && connection.live.set_model(&session, model)
                {
                    cx.notify();
                }
            })
            .ok();
            Ok(())
        })
    }

    pub fn add_rule(
        &mut self,
        change: PermissionRuleChangeParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.add_rule(&change))
    }

    fn list_prompts(&mut self, cx: &mut Context<Connection>) {
        self.read_the_newest(
            |takod| takod.list_permissions(None),
            |connection, listed, _| connection.live.apply_all_prompts(listed.permissions),
            cx,
        )
        .detach();
    }

    pub fn trust_reports(&self) -> &TrustReports {
        &self.trust
    }

    pub fn trust(&mut self, place: TrustPlace, starts_the_arm: bool, cx: &mut Context<Connection>) {
        let Some(digest) = self.trust.digest(&place) else {
            return;
        };
        let trusting = place.clone();
        let setting = self.call(cx, move |takod| takod.set_repo_trust(&trusting, &digest));
        cx.spawn(async move |this, cx| {
            let set = setting.await;
            this.update(cx, |connection, cx| {
                if set.is_err() {
                    return connection.load_trust(place, cx);
                }
                connection.trust.forget(&place);
                if let TrustPlace::Arm(arm) = place
                    && starts_the_arm
                {
                    connection.start_arm_again(arm, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn put_off_trust(&mut self, place: &TrustPlace, cx: &mut Context<Connection>) {
        self.trust.put_off(place);
        cx.notify();
    }

    pub fn review_trust(&mut self, place: &TrustPlace, cx: &mut Context<Connection>) {
        self.trust.review(place);
        cx.notify();
    }

    pub fn repo_trust(
        &mut self,
        place: TrustPlace,
        cx: &mut Context<Connection>,
    ) -> Task<Result<RepoTrust, CallError>> {
        self.call(cx, move |takod| takod.get_repo_trust(&place))
    }

    pub fn ask_before_the_cli_opens(&mut self, report: RepoTrust, cx: &mut Context<Connection>) {
        self.trust.ask_before_the_cli_opens(report);
        cx.notify();
    }

    pub fn load_trust(&mut self, place: TrustPlace, cx: &mut Context<Connection>) {
        let loading = self.repo_trust(place, cx);
        cx.spawn(async move |this, cx| {
            if let Ok(report) = loading.await {
                this.update(cx, |connection, cx| {
                    connection.trust.ask(report);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn load_trust_file(
        &mut self,
        wanted: RepoTrustFileParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<RepoTrustFile, CallError>> {
        self.call(cx, move |takod| takod.get_repo_trust_file(&wanted))
    }

    fn follow_arm_trust(&mut self, info: &SessionInfo, cx: &mut Context<Connection>) {
        for place in self.trust.follow_arms(info) {
            self.load_trust(place, cx);
        }
    }

    fn update_summary(&mut self, info: &SessionInfo) {
        let listed = self
            .sessions
            .iter_mut()
            .find(|summary| summary.session == info.session);
        if let Some(summary) = listed {
            summary.folders.clone_from(&info.folders);
            summary.scratch.clone_from(&info.scratch);
            summary.title.clone_from(&info.title);
        }
    }

    fn set_session_state(&mut self, changed: SessionStateChanged) {
        let listed = self
            .sessions
            .iter_mut()
            .find(|summary| summary.session == changed.session);
        if let Some(summary) = listed {
            summary.state = changed.state;
            summary.waits_for = changed.waits_for;
            summary.pull_requests_ended = changed.pull_requests_ended;
        }
    }

    fn note_trust_changed(&mut self, notice: RepoTrustNotice, cx: &mut Context<Connection>) {
        if !notice.state.needs_an_answer() {
            self.trust.forget(&notice.place());
            cx.notify();
        }
    }

    pub fn try_again(&mut self, cx: &mut Context<Connection>) {
        self.connect(RetryPlan::first_connect(), cx);
    }

    pub fn restart(&mut self, cx: &mut Context<Connection>) {
        let (arms, bots) = self
            .mismatch
            .as_ref()
            .map_or((0, 0), |mismatch| (mismatch.arms, mismatch.bots));
        self.set_state(LinkState::Restarting { arms, bots }, cx);
        self.call(cx, |takod| takod.quit_when_idle()).detach();
    }

    pub fn terminals_a_restart_ends(&self) -> &[RunningTerminal] {
        &self.terminals_a_restart_ends
    }

    pub fn postpone_restart(&mut self, cx: &mut Context<Connection>) {
        self.set_state(LinkState::RestartPostponed, cx);
    }

    pub fn stop_all_and_restart(&mut self, cx: &mut Context<Connection>) {
        self.restart_after_stop = true;
        self.call(cx, |takod| takod.stop_all()).detach();
    }

    pub fn stop_all(
        &mut self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<StopAllResult, CallError>> {
        self.call(cx, |takod| takod.stop_all())
    }

    pub fn respond_shown(&mut self, request: u64, cx: &mut Context<Connection>) {
        self.respond(request, Outcome::Success(json!({})), cx);
    }

    pub fn refresh(&mut self, cx: &mut Context<Connection>) -> Task<()> {
        self.list_repos(cx);
        let refreshing = self.read_the_newest(
            |takod| Ok((takod.list_sessions(), takod.status())),
            |connection, (sessions, status), cx| {
                if let Ok(listed) = sessions {
                    repo_badge::use_scratch_folders(&listed.sessions, cx);
                    connection.sessions = listed.sessions;
                    connection.sessions_loaded = true;
                    connection.list_prompts(cx);
                }
                if let Ok(status) = status {
                    connection.status = status;
                }
            },
            cx,
        );
        cx.spawn(async move |_, _| {
            refreshing.await.ok();
        })
    }

    pub fn list_repos(&mut self, cx: &mut Context<Connection>) {
        let listing = self.call(cx, |takod| takod.list_repos());
        cx.spawn(async move |this, cx| {
            let Ok(listed) = listing.await else {
                return;
            };
            this.update(cx, |connection, cx| {
                repo_badge::use_repos(&listed.repos, cx);
                connection.known_folders = without_plain_folders(listed);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn session_changed(&mut self, info: SessionInfo, cx: &mut Context<Connection>) {
        let known = self
            .live
            .session(&info.session)
            .map(LiveSession::info)
            .is_some_and(|known| known.folders == info.folders && known.repos == info.repos);
        if !known {
            repo_badge::use_repos_of_a_session(&info, cx);
            self.list_repos(cx);
        }
        self.update_summary(&info);
        self.follow_arm_trust(&info, cx);
        self.live.apply_session(info);
        self.forget_approvals_of_working_sessions();
        cx.notify();
    }

    fn connect(&mut self, plan: RetryPlan, cx: &mut Context<Connection>) {
        self.forget_takod();
        self.set_state(LinkState::Connecting, cx);
        let connector = Arc::clone(&self.connector);
        let generation = self.generation;
        self.connecting = Some(cx.spawn(async move |this, cx| {
            let attempt = keep_trying(connector, plan, this.clone(), cx).await;
            this.update(cx, |connection, cx| {
                if connection.generation == generation {
                    connection.finish_connecting(attempt, cx);
                }
            })
            .ok();
        }));
    }

    fn finish_connecting(&mut self, attempt: Attempt, cx: &mut Context<Connection>) {
        match attempt {
            Attempt::Connected(takod) => self.connected(takod, cx),
            Attempt::GaveUp => self.set_state(LinkState::NotStarted, cx),
            Attempt::NeedsApproval => self.set_state(LinkState::NeedsApproval, cx),
        }
    }

    fn connected(&mut self, takod: Arc<dyn Takod>, cx: &mut Context<Connection>) {
        self.takod = Some(Arc::clone(&takod));
        self.stop_reason = None;
        self.restart_after_stop = false;
        self.mismatch = None;
        self.live.clear();
        self.start_the_push_flows_over();
        self.incoming = Some(self.listen(takod.as_ref(), cx));
        let hello = self.call(cx, |takod| takod.hello(ClientKind::App));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let hello = hello.await;
            this.update(cx, |connection, cx| {
                if connection.generation == generation {
                    connection.said_hello(hello, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn listen(&self, takod: &dyn Takod, cx: &mut Context<Connection>) -> Task<()> {
        let (sender, mut receiver) = mpsc::unbounded();
        takod.listen(Arc::new(move |incoming| {
            let _ = sender.unbounded_send(incoming);
        }));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            while let Some(incoming) = receiver.next().await {
                let received = this.update(cx, |connection, cx| {
                    if connection.generation == generation {
                        connection.receive(incoming, cx);
                    }
                });
                if received.is_err() {
                    break;
                }
            }
        })
    }

    fn said_hello(&mut self, hello: Result<HelloResult, CallError>, cx: &mut Context<Connection>) {
        match hello {
            Ok(hello) => {
                self.meet_takod(&hello, cx);
                self.set_state(LinkState::Connected, cx);
                self.say_if_in_front(cx);
                self.refresh(cx).detach();
                self.load_settings(cx);
            }
            Err(CallError::Rpc(error)) if error.code == code::PROTOCOL_MISMATCH => {
                self.mismatched(error.data_as(), cx);
            }
            Err(CallError::Closed) => {}
            Err(_) => self.set_state(LinkState::NotStarted, cx),
        }
    }

    fn mismatched(&mut self, mismatch: Option<MismatchData>, cx: &mut Context<Connection>) {
        self.mismatch = mismatch;
        let status = self.call(cx, |takod| takod.status());
        cx.spawn(async move |this, cx| {
            let status = status.await;
            this.update(cx, |connection, cx| connection.decide_restart(status, cx))
                .ok();
        })
        .detach();
    }

    fn decide_restart(&mut self, status: Result<Status, CallError>, cx: &mut Context<Connection>) {
        let terminals = status.map(|status| status.terminals).unwrap_or_default();
        if terminals.is_empty() {
            self.restart(cx);
        } else {
            self.terminals_a_restart_ends = terminals;
            self.set_state(LinkState::WaitingForRestartAnswer, cx);
            cx.emit(ConnectionEvent::AskToRestart);
        }
    }

    fn receive(&mut self, incoming: Incoming, cx: &mut Context<Connection>) {
        match incoming {
            Incoming::Request(request) => self.answer(request, cx),
            Incoming::Notification(notification) => self.note(notification, cx),
            Incoming::Closed => self.lost(cx),
        }
    }

    fn answer(&mut self, request: Request, cx: &mut Context<Connection>) {
        if request.method != method::APP_SHOW {
            let refusal = RpcError::method_not_found(&request.method);
            self.respond(request.id, Outcome::Failure(refusal), cx);
            return;
        }
        let request_id = request.id;
        match read_params::<AppShowParams>(request.params) {
            Some(AppShowParams {
                about: About::Session(session),
                ..
            }) => self.show_session(request_id, session, cx),
            Some(what) => cx.emit(ConnectionEvent::Show {
                request: request_id,
                what,
            }),
            None => {
                let refusal = RpcError::invalid_params("about");
                self.respond(request.id, Outcome::Failure(refusal), cx);
            }
        }
    }

    fn show_session(&mut self, request: u64, session: SessionId, cx: &mut Context<Connection>) {
        let refresh = self.refresh(cx);
        cx.spawn(async move |this, cx| {
            refresh.await;
            this.update(cx, |connection, cx| {
                if connection.session(&session).is_some() {
                    let what = About::Session(session).into();
                    cx.emit(ConnectionEvent::Show { request, what });
                } else {
                    let refusal = RpcError::not_found("session", &session.0);
                    connection.respond(request, Outcome::Failure(refusal), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn note(&mut self, notification: Notification, cx: &mut Context<Connection>) {
        if can_change_a_session(&notification.method) {
            self.changes_heard += 1;
        }
        match notification.method.as_str() {
            method::STATUS_CHANGED => {
                if let Some(status) = read_params::<Status>(notification.params) {
                    self.status = status;
                    cx.notify();
                }
            }
            method::SETTINGS_CHANGED => {
                if let Some(changed) = read_params(notification.params) {
                    self.settings_changed(&changed, cx);
                }
            }
            method::FILE_FAILED => self.load_settings(cx),
            method::REPO_TRUST_ASKED => {
                if let Some(notice) = read_params::<RepoTrustNotice>(notification.params) {
                    self.load_trust(notice.place(), cx);
                }
            }
            method::REPO_TRUST_CHANGED => {
                cx.emit(ConnectionEvent::DefinitionsChanged);
                if let Some(notice) = read_params::<RepoTrustNotice>(notification.params) {
                    self.note_trust_changed(notice, cx);
                }
            }
            method::AGENT_CHANGED
            | method::AGENT_FETCHING
            | method::AGENT_LIST_CHANGED
            | method::AGENT_CATALOG_CHANGED => self.agents_changed(notification, cx),
            method::STOPPING => {
                if let Some(stopping) = read_params::<Stopping>(notification.params) {
                    self.stop_reason = Some(stopping.reason);
                }
            }
            method::SESSION_CHANGED => {
                if let Some(info) = read_params::<SessionInfo>(notification.params) {
                    self.session_changed(info, cx);
                }
            }
            method::TERMINAL_CHANGED => {
                if let Some(changed) = read_params::<TerminalChanged>(notification.params) {
                    self.terminals_changed(changed, cx);
                }
            }
            method::TERMINAL_EXITED => {
                if let Some(exited) = read_params::<TerminalExited>(notification.params) {
                    let key = self.terminals.key_of(&exited.terminal);
                    cx.emit(ConnectionEvent::TerminalExited(key, exited.exit));
                }
            }
            method::INDEX_PROGRESS => {
                if let Some(progress) = read_params(notification.params) {
                    cx.emit(ConnectionEvent::IndexProgress(progress));
                }
            }
            method::ARM_FILE_CHANGED | method::LOOP_CHANGED => {
                cx.emit(ConnectionEvent::DefinitionsChanged)
            }
            method::PRACTICE_CHANGED => {
                if let Some(changed) = read_params(notification.params) {
                    cx.emit(ConnectionEvent::PracticeChanged(changed));
                }
            }
            method::LEARNER_CHANGED => cx.emit(ConnectionEvent::LearnerChanged),
            method::NOTE_CHANGED => cx.emit(ConnectionEvent::NotesChanged),
            method::BOT_CHANGED => cx.emit(ConnectionEvent::BotsChanged),
            method::SCHEDULE_CHANGED => cx.emit(ConnectionEvent::SchedulesChanged),
            method::SCHEDULE_OUTPUT => {
                if let Some(run) = read_params(notification.params) {
                    cx.emit(ConnectionEvent::ScheduleOutput(run));
                }
            }
            method::PULL_REQUEST_CHANGED => {
                if let Some(changed) = read_params::<PullRequests>(notification.params) {
                    self.pull_requests_changed(changed, cx);
                    cx.emit(ConnectionEvent::PullRequestsChanged);
                }
            }
            method::LANGUAGE_SERVER_CHANGED => {
                if let Some(server) = read_params::<LanguageServer>(notification.params) {
                    self.language_server_changed(server, cx);
                }
            }
            method::LANGUAGE_SERVER_PROBLEMS => {
                if let Some(problems) = read_params::<LanguageServerProblems>(notification.params) {
                    cx.emit(ConnectionEvent::LanguageServerProblems(Box::new(problems)));
                }
            }
            method::LANGUAGE_SERVER_HINTS_CHANGED => {
                if let Some(changed) =
                    read_params::<LanguageServerHintsChanged>(notification.params)
                {
                    let server = ServerKey {
                        worktree: changed.worktree,
                        language: changed.language,
                    };
                    cx.emit(ConnectionEvent::LineDetailsChanged(
                        LineDetail::Hints,
                        server,
                    ));
                }
            }
            method::LANGUAGE_SERVER_COLORS_CHANGED => {
                if let Some(changed) =
                    read_params::<LanguageServerColorsChanged>(notification.params)
                {
                    let server = ServerKey {
                        worktree: changed.worktree,
                        language: changed.language,
                    };
                    cx.emit(ConnectionEvent::LineDetailsChanged(
                        LineDetail::Colors,
                        server,
                    ));
                }
            }
            method::FILE_TEXT_FOUND => {
                if let Some(found) = read_params::<TextFound>(notification.params) {
                    cx.emit(ConnectionEvent::TextFound(Box::new(found)));
                }
            }
            method::SESSION_STATE => {
                if let Some(changed) = read_params::<SessionStateChanged>(notification.params) {
                    self.set_session_state(changed);
                    cx.notify();
                }
            }
            _ => {
                if self.live.note(&notification.method, notification.params) {
                    self.forget_approvals_of_working_sessions();
                    cx.notify();
                }
            }
        }
    }

    fn lost(&mut self, cx: &mut Context<Connection>) {
        self.takod_crashed = self.stop_reason.is_none();
        let stays_stopped =
            self.stop_reason == Some(StopReason::StopAll) && !self.restart_after_stop;
        if stays_stopped {
            self.forget_takod();
            self.set_state(LinkState::Stopped, cx);
        } else {
            self.connect(RetryPlan::reconnect(), cx);
        }
    }

    fn respond(&mut self, request: u64, outcome: Outcome, cx: &mut Context<Connection>) {
        self.call(cx, move |takod| takod.respond(request, outcome))
            .detach();
    }

    fn call<R: Send + 'static>(
        &self,
        cx: &mut Context<Connection>,
        call: impl FnOnce(&dyn Takod) -> Result<R, CallError> + Send + 'static,
    ) -> Task<Result<R, CallError>> {
        let takod = self.takod.clone();
        cx.background_spawn(async move {
            match takod {
                Some(takod) => call(takod.as_ref()),
                None => Err(CallError::Closed),
            }
        })
    }

    fn forget_takod(&mut self) {
        self.fetches.clear();
        self.catalog.is_reading = false;
        self.generation += 1;
        self.takod = None;
        self.language_servers = LanguageServers::default();
    }

    fn set_state(&mut self, state: LinkState, cx: &mut Context<Connection>) {
        self.state = state;
        if state.takod_cant_answer() {
            shortcut::use_the_default_until_settings_arrive(cx);
        }
        cx.notify();
    }
}

async fn keep_trying(
    connector: Arc<dyn Connector>,
    plan: RetryPlan,
    this: WeakEntity<Connection>,
    cx: &mut AsyncApp,
) -> Attempt {
    let mut waited = Duration::ZERO;
    let mut failures = 0;
    loop {
        let connecting = Arc::clone(&connector);
        if let Ok(takod) = cx
            .background_spawn(async move { connecting.connect() })
            .await
        {
            return Attempt::Connected(takod);
        }
        if failures == 0 {
            let starting = Arc::clone(&connector);
            let started = cx
                .background_spawn(async move { starting.start_takod() })
                .await;
            if started == Err(StartError::NeedsApproval) {
                return Attempt::NeedsApproval;
            }
        }
        let delay = plan.delay(failures);
        failures += 1;
        cx.background_executor().timer(delay).await;
        waited += delay;
        if plan.gives_up(waited) {
            return Attempt::GaveUp;
        }
        if plan.shows_reconnecting(waited) {
            this.update(cx, |connection, cx| {
                connection.set_state(LinkState::Reconnecting, cx)
            })
            .ok();
        }
    }
}

fn without_plain_folders(listed: RepoListResult) -> RepoListResult {
    let is_a_repo = |listed: &ListedRepo| !listed.repo.is_a_folder();
    RepoListResult {
        repos: listed.repos.into_iter().filter(is_a_repo).collect(),
        ..listed
    }
}

fn read_params<T: DeserializeOwned>(params: Option<Value>) -> Option<T> {
    params.and_then(|params| serde_json::from_value(params).ok())
}
