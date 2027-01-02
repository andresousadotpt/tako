pub mod arm_records;
mod awake;
mod bot_runs;

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;
use tako_protocol::ask::FirstMessage;
use tako_protocol::model::ModelSetting;
use tako_protocol::notifier::{About, AppShowParams};
use tako_protocol::permission::{PermissionAsked, PermissionClosed};
use tako_protocol::pull_request::PullRequests;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::story::PullRequestReading;
use tako_protocol::storage::{RepoId, RepoListResult};
use tako_protocol::task::{Task, TaskChanged};
use tako_protocol::types::{
    ClientKind, MismatchData, RunningTerminal, SessionId, SessionListResult, SessionStateChanged,
    SessionTitle, Status, StopAllResult, StopReason, Stopping, WaitsFor,
};
use tako_protocol::{Notification, Outcome, PROTOCOL, Response, RpcError, VERSION, method};
use tokio::sync::{oneshot, watch};
use tokio::time::timeout;

use self::awake::StaysAwake;
pub use self::bot_runs::GoesOn;
use crate::activity::Activity;
use crate::agents::Agents;
use crate::arms::Arms;
use crate::arms::kept_agent::KeptAgent;
use crate::arms::side_agent::SideJob;
use crate::bots::Bots;
use crate::business_knowledge::Offers;
use crate::clients::{Clients, ConnectionId, Outbox};
use crate::config::Config;
use crate::copies::SessionCopies;
use crate::diff::cache::DiffCache;
use crate::error::without_code;
use crate::files::FileLists;
use crate::ghost_prediction::GhostPredictions;
use crate::git::Git;
use crate::language_servers::LanguageServers;
use crate::learner::Learner;
use crate::learner::counter::Counter;
use crate::learner::debt::SessionsMadeAt;
use crate::loops::record::TaskRun;
use crate::loops::store::Runs;
use crate::mcp::Mcp;
use crate::mode_methods;
use crate::notifications::{Event, Notifications};
use crate::plain_folders;
use crate::practice::Practice;
use crate::practice::try_it::Tries;
use crate::pull_request_story::PullRequestStories;
use crate::pull_requests::PullRequestStore;
use crate::repo_methods;
use crate::schedules::Schedules;
use crate::scratch::{self, ceiling};
use crate::secrets::cache::CachedStore;
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::sessions::state::{self, States};
use crate::sessions::{self, Opened, Sessions, TakenOut, title};
use crate::storage::Storage;
use crate::story;
use crate::tasks::{self, Tasks, redact_task};
use crate::terminals::Terminals;
use crate::timer::Timer;
use crate::trust::Trust;
use crate::usage::Usage;
use crate::worktrees::live::LiveWorktrees;
use crate::worktrees::stories;

pub const APP_REPLY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Default, Clone, Copy)]
struct Work {
    arms: u32,
    bots: u32,
    sends: u32,
    schedules: u32,
}

impl Work {
    fn is_idle(&self) -> bool {
        self.arms == 0 && self.bots == 0 && self.sends == 0 && self.schedules == 0
    }
}

#[derive(Default)]
struct Shared {
    sessions: Sessions,
    tasks: Tasks,
    clients: Clients,
    work: Work,
    draining: bool,
    to_show: Option<AppShowParams>,
    sent_states: States,
}

impl Shared {
    fn status(&self, terminals: Vec<RunningTerminal>) -> Status {
        let terminals: Vec<RunningTerminal> = terminals
            .into_iter()
            .map(|terminal| self.with_its_session(terminal))
            .collect();
        Status {
            sessions: self.sessions.count(),
            arms: self.work.arms,
            bots: self.work.bots,
            shells: count(&terminals),
            terminals,
            draining: self.draining,
        }
    }

    fn title_of(&self, session: &SessionId) -> Option<String> {
        let file = self.sessions.get(session)?;
        title::of(file).or_folders(self.sessions.your_folders_of(file))
    }

    fn with_its_session(&self, terminal: RunningTerminal) -> RunningTerminal {
        let Some(file) = self.sessions.get(&terminal.session) else {
            return terminal;
        };
        let folder = terminal.folder.as_deref();
        RunningTerminal {
            repo: folder.and_then(|folder| file.repo_in(folder)).cloned(),
            session_title: title::of(file).or_folders(self.sessions.your_folders_of(file)),
            ..terminal
        }
    }

    fn works_for_a_bot(&self, arm: &ArmId) -> bool {
        let record = self.sessions.record(arm);
        record.is_some_and(|(file, _)| !file.is_yours())
    }

    fn notify_apps(&self, method: &str, params: impl Serialize) {
        let params = serde_json::to_value(params).ok();
        self.clients.notify_apps(&Notification::new(method, params));
    }

    fn notify_status_changed(&self, terminals: &Terminals) {
        self.notify_apps(method::STATUS_CHANGED, self.status(terminals.running()));
    }
}

fn count(terminals: &[RunningTerminal]) -> u32 {
    u32::try_from(terminals.len()).unwrap_or(u32::MAX)
}

pub struct Daemon {
    config: Config,
    secrets: Arc<CachedStore>,
    storage: Storage,
    agents: Agents,
    arms: Arms,
    runs: Runs,
    mcp: Mcp,
    trust: Trust,
    git: Git,
    worktrees: LiveWorktrees,
    diffs: DiffCache,
    file_lists: FileLists,
    copies: Arc<SessionCopies>,
    language_servers: LanguageServers,
    ghost_predictions: GhostPredictions,
    pull_requests: PullRequestStore,
    pull_request_stories: PullRequestStories,
    terminals: Terminals,
    usage: Usage,
    activity: Activity,
    learner: Learner,
    line_counter: Counter,
    practice: Practice,
    practice_words: Arc<KeptAgent>,
    memory_cleanup: Arc<KeptAgent>,
    practice_tries: Tries,
    rule_offers: Offers,
    timer: Mutex<Timer>,
    schedules: Schedules,
    bots: Bots,
    notifications: Notifications,
    awake: StaysAwake,
    shared: Mutex<Shared>,
    stop: watch::Sender<Option<StopReason>>,
    next_connection: AtomicU64,
}

impl Daemon {
    pub fn new(mut config: Config) -> Daemon {
        let secrets = Arc::new(CachedStore::new(Arc::clone(&config.secrets)));
        config.secrets = Arc::clone(&secrets) as _;
        Daemon {
            secrets,
            storage: Storage::new(&config),
            agents: Agents::new(&config.home, &config.cache, config.shipped_agents.clone()),
            arms: Arms::default(),
            runs: Runs::new(&config.home),
            mcp: Mcp::default(),
            trust: Trust::default(),
            git: Git::new(&config.git, &config.home)
                .with_ceiling(ceiling::above_scratch_folders(&config.home))
                .with_worktrees_in(&config.home),
            worktrees: LiveWorktrees::default(),
            diffs: DiffCache::default(),
            file_lists: FileLists::in_home(&config.home),
            copies: Arc::default(),
            language_servers: LanguageServers::default(),
            ghost_predictions: GhostPredictions::default(),
            pull_requests: PullRequestStore::new(&config.home),
            pull_request_stories: PullRequestStories::default(),
            terminals: Terminals::default(),
            usage: Usage::new(&config.home, &config.cache),
            activity: Activity::new(&config.home),
            learner: Learner::new(&config.home),
            line_counter: Counter::default(),
            practice: Practice::new(&config.home),
            practice_words: KeptAgent::new(SideJob::PracticeWords),
            memory_cleanup: KeptAgent::new(SideJob::MemoryCleanup),
            practice_tries: Tries::default(),
            rule_offers: Offers::default(),
            timer: Mutex::new(Timer::load(&config.home, config.clock.now().timestamp())),
            schedules: Schedules::new(&config.home),
            bots: Bots::default(),
            notifications: Notifications::default(),
            awake: StaysAwake::default(),
            shared: Mutex::new(Shared {
                sessions: Sessions::new(&config.home),
                tasks: Tasks::new(&config.home),
                ..Shared::default()
            }),
            config,
            stop: watch::Sender::new(None),
            next_connection: AtomicU64::new(1),
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn secret_values(&self) -> Arc<[String]> {
        self.secrets.values()
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    pub fn agents(&self) -> &Agents {
        &self.agents
    }

    pub fn pull_request_stories(&self) -> &PullRequestStories {
        &self.pull_request_stories
    }

    pub fn arms(&self) -> &Arms {
        &self.arms
    }

    pub fn runs(&self) -> &Runs {
        &self.runs
    }

    pub fn change_run<T>(
        &self,
        session: &SessionId,
        change: impl FnOnce(&mut TaskRun) -> T,
    ) -> Option<T> {
        let changed = self.runs.change(session, &self.secret_values(), change);
        tasks::show_run(self, session);
        changed
    }

    pub fn mcp(&self) -> &Mcp {
        &self.mcp
    }

    pub fn trust(&self) -> &Trust {
        &self.trust
    }

    pub fn worktrees(&self) -> &LiveWorktrees {
        &self.worktrees
    }

    pub fn diffs(&self) -> &DiffCache {
        &self.diffs
    }

    pub fn file_lists(&self) -> &FileLists {
        &self.file_lists
    }

    pub fn copies(&self) -> &SessionCopies {
        &self.copies
    }

    pub async fn end_copies_of(&self, session: &SessionId) {
        let (copies, session) = (Arc::clone(&self.copies), session.clone());
        let ended = tokio::task::spawn_blocking(move || copies.end(&session)).await;
        if let Err(error) = ended {
            tracing::warn!(%error, "can't end the copies of a session");
        }
    }

    pub fn activity(&self) -> &Activity {
        &self.activity
    }

    pub fn practice(&self) -> &Practice {
        &self.practice
    }

    pub fn learner(&self) -> &Learner {
        &self.learner
    }

    pub fn line_counter(&self) -> &Counter {
        &self.line_counter
    }

    pub fn timer(&self) -> MutexGuard<'_, Timer> {
        self.timer.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn schedules(&self) -> &Schedules {
        &self.schedules
    }

    pub fn bots(&self) -> &Bots {
        &self.bots
    }

    pub fn notifications(&self) -> &Notifications {
        &self.notifications
    }

    pub fn rule_offers(&self) -> &Offers {
        &self.rule_offers
    }

    pub fn usage(&self) -> &Usage {
        &self.usage
    }

    pub fn memory_cleanup(&self) -> &Arc<KeptAgent> {
        &self.memory_cleanup
    }

    pub fn practice_words(&self) -> &Arc<KeptAgent> {
        &self.practice_words
    }

    pub fn practice_tries(&self) -> &Tries {
        &self.practice_tries
    }

    pub fn ghost_predictions(&self) -> &GhostPredictions {
        &self.ghost_predictions
    }

    pub fn language_servers(&self) -> &LanguageServers {
        &self.language_servers
    }

    pub fn has_ready_app(&self) -> bool {
        self.shared().clients.has_ready_app()
    }

    pub fn pull_requests(&self) -> &PullRequestStore {
        &self.pull_requests
    }

    pub fn terminals(&self) -> &Terminals {
        &self.terminals
    }

    pub fn notify_status_changed(&self) {
        self.shared().notify_status_changed(&self.terminals);
    }

    pub fn git_without_your_path(&self) -> &Git {
        &self.git
    }

    pub async fn git(&self) -> Git {
        let your_path = self.agents.env().await.path;
        self.git.clone().with_search_path(your_path)
    }

    pub fn notify_apps(&self, method: &str, params: impl Serialize) {
        self.shared().notify_apps(method, params);
    }

    pub fn pull_requests_changed(&self, state: &PullRequests) {
        let mut shared = self.shared();
        shared.notify_apps(method::PULL_REQUEST_CHANGED, state);
        self.send_session_states(&mut shared);
    }

    pub fn notify_connections(
        &self,
        connections: &[ConnectionId],
        method: &str,
        params: impl Serialize,
    ) {
        let params = serde_json::to_value(params).ok();
        self.shared()
            .clients
            .notify(connections, &Notification::new(method, params));
    }

    pub fn refuse_new_work(&self) -> Result<(), RpcError> {
        if self.shared().draining {
            return Err(RpcError::draining(StopReason::Idle));
        }
        Ok(())
    }

    pub fn session_folders(&self, session: &SessionId) -> Result<Vec<PathBuf>, RpcError> {
        self.shared()
            .sessions
            .folders(session)
            .ok_or_else(|| RpcError::not_found("session", &session.0))
    }

    pub fn load_sessions(&self) {
        let mut shared = self.shared();
        shared.sessions.load();
        self.arms.number_after(shared.sessions.arm_ids());
        let sessions = shared.sessions.ids();
        shared.tasks.load(&sessions);
        let tasks = sessions.iter().filter_map(|session| {
            let task = shared.tasks.get(session)?;
            Some((session.clone(), task.task.clone()))
        });
        let has_a_prompt = |arm: &ArmId| {
            let record = shared.sessions.record(arm);
            record.is_some_and(|(_, record)| !record.queue.is_empty())
        };
        self.runs.load(tasks, has_a_prompt);
        for run in sessions.iter().filter_map(|session| self.runs.get(session)) {
            shared.tasks.show(&run, &self.secret_values()).ok();
        }
        self.pull_requests.load(&sessions);
        shared.sent_states = self.session_states(&shared);
    }

    pub fn task(&self, session: &SessionId) -> Option<Task> {
        let mut task = self.shared().tasks.get(session).cloned()?;
        redact_task(&mut task, &self.secret_values());
        Some(task)
    }

    pub(crate) fn with_tasks<T>(&self, read: impl FnOnce(&Tasks) -> T) -> T {
        read(&self.shared().tasks)
    }

    pub(crate) fn change_tasks<T>(
        &self,
        session: &SessionId,
        change: impl FnOnce(&mut Tasks, &[String]) -> Result<T, RpcError>,
    ) -> Result<T, RpcError> {
        let known_values = self.secret_values();
        let mut shared = self.shared();
        if shared.sessions.get(session).is_none() {
            return Err(RpcError::not_found("session", &session.0));
        }
        let result = change(&mut shared.tasks, &known_values)?;
        if let Some(task) = shared.tasks.get(session).cloned() {
            let session = session.clone();
            shared.notify_apps(method::TASK_CHANGED, TaskChanged { session, task });
        }
        self.send_session_states(&mut shared);
        drop(shared);
        stories::tell_viewers(self, session);
        Ok(result)
    }

    pub fn session_file(&self, session: &SessionId) -> Result<SessionFile, RpcError> {
        self.shared()
            .sessions
            .get(session)
            .cloned()
            .ok_or_else(|| RpcError::not_found("session", &session.0))
    }

    pub fn session_titles(&self) -> Vec<(SessionId, SessionTitle)> {
        let shared = self.shared();
        let files = shared.sessions.newest_first().iter();
        files
            .map(|file| (file.session.clone(), title::of(file)))
            .collect()
    }

    pub fn sessions_made_at(&self) -> SessionsMadeAt {
        let shared = self.shared();
        let files = shared.sessions.newest_first().iter();
        files
            .map(|file| (file.session.clone(), file.session_made_at.clone()))
            .collect()
    }

    pub fn session_with_worktree(&self, worktree: &Path) -> Option<SessionFile> {
        self.shared().sessions.with_worktree(worktree).cloned()
    }

    pub fn newest_arm(&self) -> Option<ArmRecord> {
        let shared = self.shared();
        let mut files = shared.sessions.yours();
        files.find_map(|file| file.arms.last().cloned())
    }

    pub fn sessions_in(&self, folder: &Path) -> Vec<(SessionId, PathBuf)> {
        let of_each_session = |file: &SessionFile| {
            let folders = file.folders.iter().cloned();
            let sessions = iter::repeat(file.session.clone());
            sessions.zip(folders).collect::<Vec<_>>()
        };
        let mut all: Vec<(SessionId, PathBuf)> = {
            let shared = self.shared();
            let files = shared.sessions.newest_first().iter();
            files.flat_map(of_each_session).collect()
        };
        let real = |folder: &Path| fs::canonicalize(folder).ok();
        let wanted = real(folder);
        all.retain(|(_, one)| one == folder || real(one).is_some_and(|one| Some(one) == wanted));
        all
    }

    pub fn arms_and_their_folders(&self) -> Vec<(ArmId, Vec<PathBuf>)> {
        let shared = self.shared();
        let mut arms = Vec::new();
        for file in shared.sessions.newest_first() {
            for record in &file.arms {
                let own = record.your_folder().map(Path::to_path_buf);
                let folders = file.folders.iter().cloned().chain(own).collect();
                arms.push((record.arm.clone(), folders));
            }
        }
        arms
    }

    pub fn sessions_with_a_loading_pull_request(&self) -> Vec<SessionId> {
        let shared = self.shared();
        let files = shared.sessions.newest_first().iter();
        files
            .filter(|file| {
                let theirs = file.pull_request.as_ref();
                theirs.is_some_and(|theirs| theirs.reading == PullRequestReading::Loading)
            })
            .map(|file| file.session.clone())
            .collect()
    }

    pub fn change_session(
        &self,
        session: &SessionId,
        change: impl FnOnce(&mut SessionFile),
    ) -> Option<SessionFile> {
        let changed = self.shared().sessions.change(session, change)?;
        self.notify_session_changed(&changed);
        Some(changed)
    }

    pub fn rename_session(&self, session: &SessionId, typed: &str) -> Result<(), RpcError> {
        let title = title::from_you(typed, &self.secret_values());
        self.change_session_if_written(session, |file| file.title = title)
            .map(drop)
    }

    pub fn change_session_if_written(
        &self,
        session: &SessionId,
        change: impl FnOnce(&mut SessionFile),
    ) -> Result<SessionFile, RpcError> {
        let changed = self.shared().sessions.change_if_written(session, change);
        let file = changed
            .ok_or_else(|| RpcError::not_found("session", &session.0))?
            .map_err(|error| RpcError::internal(without_code(&error)))?;
        self.notify_session_changed(&file);
        Ok(file)
    }

    pub fn worktrees_and_their_repos(&self) -> Vec<(PathBuf, PathBuf)> {
        let of_each_session = |file: &SessionFile| {
            let worktrees = file.arms.iter().filter_map(|record| {
                let repo = file.folder_of(&record.repo)?;
                Some((record.worktree()?.worktree.clone(), repo.to_path_buf()))
            });
            worktrees.collect::<Vec<_>>()
        };
        let shared = self.shared();
        let files = shared.sessions.newest_first().iter();
        files.flat_map(of_each_session).collect()
    }

    pub fn folders_arms_worked_in(&self) -> Vec<PathBuf> {
        let shared = self.shared();
        let files = shared.sessions.newest_first().iter();
        files
            .flat_map(SessionFile::folders_arms_worked_in)
            .collect()
    }

    pub fn folders_of_known_repos(&self) -> Vec<PathBuf> {
        let shared = self.shared();
        let repos = repo_methods::list(&self.config.home, shared.sessions.newest_first());
        repos.into_iter().flat_map(|repo| repo.folders).collect()
    }

    pub fn sessions_with_an_unfinished_save(&self) -> Vec<SessionFile> {
        let shared = self.shared();
        let files = shared.sessions.newest_first().iter();
        files
            .filter(|file| file.saving.is_some() || file.saved.is_some())
            .cloned()
            .collect()
    }

    pub fn take_out_session(&self, session: &SessionId) -> Option<TakenOut> {
        let taken = self.shared().sessions.take_out(session);
        self.worktrees.plan_again();
        taken
    }

    pub fn put_back_session(&self, taken: TakenOut) {
        self.shared().sessions.put_back(taken);
        self.worktrees.plan_again();
    }

    pub fn delete_session_files(&self, session: &SessionId) -> io::Result<()> {
        let mut shared = self.shared();
        shared.tasks.remove(session)?;
        shared.sessions.delete_file(session)
    }

    pub fn session_deleted(&self, session: &SessionId) {
        self.runs.forget(session);
        self.worktrees.stop_every_view_of(session);
        self.arms.forget_histories_of(session);
        self.activity.forget(session);
        self.pull_requests.forget(session);
        self.pull_request_stories.forget(session);
        let mut shared = self.shared();
        let is_about_it =
            |wanted: &mut AppShowParams| wanted.about == About::Session(session.clone());
        shared.to_show.take_if(is_about_it);
        shared.notify_status_changed(&self.terminals);
        self.send_session_states(&mut shared);
    }

    pub fn repo_that_stays(&self, session: &SessionId, repo: &RepoId) -> Option<RepoId> {
        let file = self.session_file(session).ok();
        let goes_away =
            file.is_some_and(|file| scratch::is_the_repo_of(&self.config.home, &file, repo));
        (!goes_away).then(|| repo.clone())
    }

    pub fn forget_scratch_folder_of(&self, file: &SessionFile) {
        if let Some(folder) = scratch::own_folder(&self.config.home, file) {
            self.trust.forget(&folder);
            self.file_lists.forget(&folder);
        }
    }

    pub fn session_of(&self, arm: &ArmId) -> Option<SessionId> {
        self.shared().sessions.session_of(arm)
    }

    pub fn change_arm_record(&self, arm: &ArmId, change: impl FnOnce(&mut ArmRecord)) {
        let Some(session) = self.shared().sessions.session_of(arm) else {
            return;
        };
        self.change_session(&session, |file| {
            if let Some(record) = file.arm_mut(arm) {
                change(record);
            }
        });
    }

    pub fn add_repos(&self, session: &SessionId, identified: &[(PathBuf, Option<RepoId>)]) {
        let lacks_one = self
            .shared()
            .sessions
            .get(session)
            .is_some_and(|file| file.lacks_a_repo(identified));
        if lacks_one {
            self.change_session(session, |file| file.add_repos(identified));
        }
    }

    pub fn fit_the_mode(&self, session: &SessionId) -> Option<PermissionMode> {
        let file = self.session_file(session).ok()?;
        let plain = plain_folders::among(&self.config, &file);
        let your_default = mode_methods::default_mode(self);
        let mut fitted = file.clone();
        plain_folders::fit(&mut fitted, &plain, your_default);
        if fitted == file {
            return None;
        }
        self.change_session(session, |file| {
            plain_folders::fit(file, &plain, your_default);
        });
        (fitted.mode != file.mode).then_some(fitted.mode)
    }

    pub fn set_session_mode(&self, session: &SessionId, mode: PermissionMode) {
        self.change_session(session, |file| {
            file.mode = mode;
            file.picked_mode = true;
        });
    }

    pub fn turn_started(&self, arm: &ArmId) {
        self.arms.set_in_turn(arm, true);
        if let Some(session) = self.runs.arm_works(arm, &self.secret_values()) {
            tasks::show_run(self, &session);
        }
        self.worktrees.plan_again();
        let mut shared = self.shared();
        if !shared.works_for_a_bot(arm) {
            shared.work.arms += 1;
        }
        self.stay_awake_for(shared.work);
        shared.notify_status_changed(&self.terminals);
        self.send_session_states(&mut shared);
    }

    pub fn turn_ended(&self, arm: &ArmId) {
        self.arms.set_in_turn(arm, false);
        self.failed_arms_turn_ended(arm);
    }

    pub fn send_started(&self) {
        self.shared().work.sends += 1;
    }

    pub fn send_ended(&self) {
        self.work_ended(|work| work.sends = work.sends.saturating_sub(1));
    }

    pub fn schedule_started(&self) {
        self.shared().work.schedules += 1;
    }

    pub fn schedule_ended(&self) {
        self.work_ended(|work| work.schedules = work.schedules.saturating_sub(1));
    }

    fn work_ended(&self, take_off: impl FnOnce(&mut Work)) {
        let is_idle_drain = {
            let mut shared = self.shared();
            take_off(&mut shared.work);
            self.stay_awake_for(shared.work);
            shared.draining && shared.work.is_idle()
        };
        if is_idle_drain {
            self.stop(StopReason::Idle);
        }
    }

    pub fn failed_arms_turn_ended(&self, arm: &ArmId) {
        self.worktrees.turn_ended(arm);
        let is_idle_drain = {
            let mut shared = self.shared();
            if !shared.works_for_a_bot(arm) {
                shared.work.arms = shared.work.arms.saturating_sub(1);
            }
            self.stay_awake_for(shared.work);
            shared.notify_status_changed(&self.terminals);
            self.send_session_states(&mut shared);
            shared.draining && shared.work.is_idle()
        };
        if is_idle_drain {
            self.stop(StopReason::Idle);
        }
    }

    pub fn notify_permission_asked(&self, asked: PermissionAsked) {
        let mut shared = self.shared();
        shared.notify_apps(method::PERMISSION_ASKED, asked);
        self.send_session_states(&mut shared);
    }

    pub fn notify_permission_closed(&self, closed: PermissionClosed) {
        let mut shared = self.shared();
        shared.notify_apps(method::PERMISSION_CLOSED, closed);
        self.send_session_states(&mut shared);
    }

    fn session_states(&self, shared: &Shared) -> States {
        let mut states = self.arms.session_states();
        state::add_waits(&mut states, shared.tasks.waits());
        state::add_waits(&mut states, shared.sessions.with_a_failed_arm());
        state::add_ended_pull_requests(&mut states, self.pull_requests.ended());
        for file in shared.sessions.of_bots() {
            states.remove(&file.session);
        }
        states
    }

    fn send_session_states(&self, shared: &mut Shared) {
        let now = self.session_states(shared);
        for changed in state::changes(&shared.sent_states, &now) {
            self.tell_if_it_waits(shared, &changed);
            shared.notify_apps(method::SESSION_STATE, changed);
        }
        shared.sent_states = now;
    }

    fn tell_if_it_waits(&self, shared: &Shared, changed: &SessionStateChanged) {
        let session = &changed.session;
        let waited_before = state::of(&shared.sent_states, session).waits_for;
        if waited_before == changed.waits_for {
            return;
        }
        let event = match changed.waits_for {
            Some(WaitsFor::Guess) => {
                let title = shared.title_of(session).unwrap_or_default();
                Some(Event::guess_waits(session, title))
            }
            Some(WaitsFor::Permission) if !shared.clients.has_ready_app() => {
                self.permission_asked_in(session)
            }
            _ => None,
        };
        let had_one = matches!(waited_before, Some(WaitsFor::Guess | WaitsFor::Permission));
        if let Some(event) = event {
            self.notifications.tell(event);
        } else if had_one {
            self.notifications.clear(&About::Session(session.clone()));
        }
    }

    fn permission_asked_in(&self, session: &SessionId) -> Option<Event> {
        let (agent, asked) = self.arms.newest_permission(session)?;
        let agent = self.agents.shown_name(&agent);
        Some(Event::agent_asks(session, &agent, &asked.tool_call))
    }

    pub fn next_connection_id(&self) -> ConnectionId {
        self.next_connection.fetch_add(1, Ordering::Relaxed)
    }

    pub fn subscribe_stop(&self) -> watch::Receiver<Option<StopReason>> {
        self.stop.subscribe()
    }

    pub fn is_stopping(&self) -> bool {
        self.stop.borrow().is_some()
    }

    pub fn status(&self) -> Status {
        let terminals = self.terminals.running();
        self.shared().status(terminals)
    }

    pub fn mismatch_data(&self) -> MismatchData {
        let work = self.shared().work;
        MismatchData {
            takod_protocol: PROTOCOL,
            takod_version: VERSION.to_string(),
            arms: work.arms,
            bots: work.bots,
            shells: count(&self.terminals.running()),
        }
    }

    pub fn register(
        &self,
        connection: ConnectionId,
        kind: ClientKind,
        protocol_matches: bool,
        outbox: Outbox,
    ) -> Option<AppShowParams> {
        let mut shared = self.shared();
        shared
            .clients
            .add(connection, kind, protocol_matches, outbox);
        if kind == ClientKind::App && protocol_matches {
            shared.to_show.take()
        } else {
            None
        }
    }

    pub fn forget(&self, connection: ConnectionId) {
        self.shared().clients.remove(connection);
        self.notifications.connection_ended(connection);
        self.worktrees.stop_viewing(connection);
    }

    pub fn ask_connection(
        &self,
        connection: ConnectionId,
        method: &str,
        params: impl Serialize,
    ) -> Option<oneshot::Receiver<Outcome>> {
        let params = serde_json::to_value(params).ok()?;
        self.shared().clients.ask(connection, method, params)
    }

    pub fn deliver_reply(&self, connection: ConnectionId, response: Response) {
        self.shared().clients.deliver(connection, response);
    }

    pub fn open_session(
        &self,
        folders: Vec<PathBuf>,
        model: Option<ModelSetting>,
    ) -> Result<SessionId, RpcError> {
        let session = self.open_session_file(folders, Sessions::open)?;
        self.set_model_of(&session, model);
        Ok(session)
    }

    pub fn open_session_with_no_folder(
        &self,
        model: Option<ModelSetting>,
    ) -> Result<SessionId, RpcError> {
        let session = self.write_session_file(Sessions::open_with_no_folder)?;
        self.set_model_of(&session, model);
        Ok(session)
    }

    pub fn open_new_session(
        &self,
        folders: Vec<PathBuf>,
        model: Option<ModelSetting>,
    ) -> Result<SessionId, RpcError> {
        let session = self.open_session_file(folders, Sessions::open_new)?;
        self.set_model_of(&session, model);
        Ok(session)
    }

    fn set_model_of(&self, session: &SessionId, model: Option<ModelSetting>) {
        if let Some(model) = model {
            self.change_session(session, |file| file.model = Some(model));
        }
    }

    pub fn open_session_to_ask(
        &self,
        folder: Option<PathBuf>,
        first_message: FirstMessage,
        title: Option<String>,
    ) -> Result<SessionId, RpcError> {
        if let Some(folder) = &folder {
            sessions::check_folders(std::slice::from_ref(folder))?;
        }
        self.write_session_file(|sessions, mode| {
            sessions.open_with_first_message(folder, mode, first_message, title)
        })
    }

    pub fn forget_first_message(&self, session: &SessionId) {
        let has_one = self
            .session_file(session)
            .is_ok_and(|file| file.first_message.is_some());
        if has_one {
            self.change_session(session, |file| file.first_message = None);
        }
    }

    pub fn keep_first_prompt(&self, session: &SessionId, prompt: &str) {
        let is_first = self
            .session_file(session)
            .is_ok_and(|file| file.arms.is_empty() && file.first_prompt.is_none());
        if is_first {
            let kept = story::from_prompt(prompt, &self.secret_values());
            self.change_session(session, |file| file.first_prompt = kept);
        }
    }

    pub fn open_session_for_a_pull_request(
        &self,
        link: PullRequestLink,
    ) -> Result<SessionId, RpcError> {
        self.write_session_file(|sessions, mode| sessions.open_for_a_pull_request(link, mode))
    }

    fn open_session_file(
        &self,
        folders: Vec<PathBuf>,
        open: impl FnOnce(&mut Sessions, Vec<PathBuf>, PermissionMode) -> io::Result<Opened>,
    ) -> Result<SessionId, RpcError> {
        sessions::check_folders(&folders)?;
        self.write_session_file(|sessions, mode| open(sessions, folders, mode))
    }

    fn write_session_file(
        &self,
        open: impl FnOnce(&mut Sessions, PermissionMode) -> io::Result<Opened>,
    ) -> Result<SessionId, RpcError> {
        let mode = mode_methods::default_mode(self);
        let mut shared = self.shared();
        if shared.draining {
            return Err(RpcError::draining(StopReason::Idle));
        }
        let opened = open(&mut shared.sessions, mode).map_err(|error| {
            RpcError::internal(format!("Can't write the session file: {error}"))
        })?;
        if opened.is_new {
            shared.notify_status_changed(&self.terminals);
        }
        drop(shared);
        self.fit_the_mode(&opened.session);
        Ok(opened.session)
    }

    pub fn list_sessions(&self) -> SessionListResult {
        let shared = self.shared();
        let states = self.session_states(&shared);
        SessionListResult {
            sessions: shared.sessions.list(&states),
        }
    }

    pub fn folders_used_with(&self, folder: &Path) -> Vec<PathBuf> {
        let shared = self.shared();
        let sessions = shared.sessions.newest_first().iter();
        let with_it = sessions.filter(|file| file.folders.iter().any(|one| one == folder));
        let folders: BTreeSet<&PathBuf> = with_it.flat_map(|file| &file.folders).collect();
        folders.into_iter().cloned().collect()
    }

    pub fn list_repos(&self) -> RepoListResult {
        let shared = self.shared();
        RepoListResult {
            repos: repo_methods::list(&self.config.home, shared.sessions.newest_first()),
            last_used: shared.sessions.last_used(),
        }
    }

    pub async fn show_in_app(&self, wanted: impl Into<AppShowParams>) -> bool {
        let Some(reply) = self.ask_app_to_show(wanted.into()) else {
            return false;
        };
        matches!(
            timeout(APP_REPLY_TIMEOUT, reply).await,
            Ok(Ok(Outcome::Success(_)))
        )
    }

    fn ask_app_to_show(&self, wanted: AppShowParams) -> Option<oneshot::Receiver<Outcome>> {
        let mut shared = self.shared();
        if !shared.clients.has_ready_app() {
            shared.to_show = Some(wanted);
            return None;
        }
        let params = serde_json::to_value(wanted).ok()?;
        shared.clients.ask_newest_app(method::APP_SHOW, params)
    }

    pub fn quit_when_idle(&self) {
        let is_idle = {
            let mut shared = self.shared();
            if !shared.draining {
                shared.draining = true;
                shared.notify_status_changed(&self.terminals);
            }
            shared.work.is_idle()
        };
        if is_idle {
            self.stop(StopReason::Idle);
        }
    }

    pub fn stop_all_work(&self) -> StopAllResult {
        let mut shared = self.shared();
        let stopped = shared.work;
        shared.work = Work::default();
        self.stay_awake_for(shared.work);
        shared.draining = true;
        StopAllResult {
            arms: stopped.arms,
            bots: stopped.bots,
            shells: count(&self.terminals.running()),
        }
    }

    pub fn stop(&self, reason: StopReason) {
        let mut shared = self.shared();
        if self.is_stopping() {
            return;
        }
        shared.notify_apps(method::STOPPING, Stopping { reason });
        shared.clients.clear();
        self.stop.send_replace(Some(reason));
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::code;

    use super::*;

    fn daemon() -> Daemon {
        Daemon::new(Config::new(PathBuf::from("/unused")))
    }

    #[test]
    fn a_running_push_ends_before_takod_quits() {
        let daemon = daemon();
        daemon.send_started();
        daemon.quit_when_idle();
        assert_eq!(*daemon.subscribe_stop().borrow(), None);
        daemon.send_ended();
        assert_eq!(*daemon.subscribe_stop().borrow(), Some(StopReason::Idle));
    }

    #[test]
    fn a_running_schedule_ends_before_takod_quits() {
        let daemon = daemon();
        daemon.schedule_started();
        daemon.quit_when_idle();
        assert_eq!(*daemon.subscribe_stop().borrow(), None);
        daemon.schedule_ended();
        assert_eq!(*daemon.subscribe_stop().borrow(), Some(StopReason::Idle));
    }

    #[test]
    fn a_draining_takod_refuses_new_sessions() {
        let daemon = daemon();
        daemon.shared().draining = true;
        let folder = tempfile::tempdir().unwrap();
        let error = daemon
            .open_session(vec![folder.path().to_path_buf()], None)
            .unwrap_err();
        assert_eq!(error.code, code::DRAINING);
    }

    #[test]
    fn quit_when_idle_waits_while_an_arm_runs() {
        let daemon = daemon();
        daemon.shared().work.arms = 1;
        daemon.quit_when_idle();
        assert!(daemon.status().draining);
        assert_eq!(*daemon.subscribe_stop().borrow(), None);
    }

    #[test]
    fn quit_when_idle_stops_at_once_when_idle() {
        let daemon = daemon();
        daemon.quit_when_idle();
        assert_eq!(*daemon.subscribe_stop().borrow(), Some(StopReason::Idle));
    }

    #[test]
    fn stop_all_reports_what_it_stopped() {
        let daemon = daemon();
        daemon.shared().work = Work {
            arms: 2,
            bots: 1,
            sends: 0,
            schedules: 1,
        };
        let stopped = daemon.stop_all_work();
        assert_eq!(
            stopped,
            StopAllResult {
                arms: 2,
                bots: 1,
                shells: 0
            }
        );
        assert_eq!(daemon.status().arms, 0);
    }

    #[test]
    fn a_session_opened_with_no_app_waits_for_the_app() {
        let daemon = daemon();
        let session = About::Session(SessionId("1".to_string()));
        assert!(daemon.ask_app_to_show(session.clone().into()).is_none());
        let (outbox, _lines) = tokio::sync::mpsc::unbounded_channel();
        let to_show = daemon.register(1, ClientKind::App, true, outbox);
        assert_eq!(to_show, Some(session.into()));
    }
}
