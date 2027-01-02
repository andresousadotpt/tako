pub mod agent_session;
pub mod attach;
pub mod batch;
mod call_order;
pub mod cli_writes;
pub mod comeback;
pub mod context_meter;
pub mod failure;
pub mod first_write;
mod fixes;
pub mod gate;
pub mod holder;
pub mod kept_agent;
pub mod limits;
pub mod model;
pub mod modes;
pub mod old_thread;
pub mod other_folder;
pub mod pause;
pub mod permissions;
pub mod place;
mod push_guard;
pub mod queued;
pub mod redaction;
pub mod runner;
pub mod side_agent;
pub mod signed_out;
pub mod temp;
pub mod with_no_repo;
pub mod workplace;
pub mod write_lock;
pub mod writes;

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use agent_client_protocol::v1::schema::RequestPermissionRequest;
use serde_json::{Value, json};
use tako_protocol::RpcError;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{
    ArmId, ArmParams, ArmPaused, ArmUpdate, ArmWaits, FolderAddedUpdate, SavedAsAFolderUpdate,
};
use tako_protocol::method;
use tako_protocol::mode::{ArmMode, ArmModeOutcome};
use tako_protocol::model::ArmModel;
use tako_protocol::permission::{PermissionAsked, PermissionClosed, PermissionId};
use tako_protocol::session::ArmPause;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use time::OffsetDateTime;
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio::time::{Instant, sleep, sleep_until};

use self::attach::Lock;
use self::call_order::CallOrder;
use self::comeback::{Comeback, Opened, Queued};
use self::pause::{DRAIN_GAP, Pause, PauseQueue, RateLimit, Waiting};
use self::permissions::{AlwaysAllow, Permissions, Reply};
use self::queued::QueuedPrompt;
use self::redaction::redact_shown;
use self::write_lock::WriteLocks;
use crate::ask::steps;
use crate::daemon::Daemon;
use crate::loops::prompt::your_words;
use crate::sessions::file::SessionFile;
use crate::sessions::state::{self, States};

pub const YOUR_MESSAGE: &str = "user_message_chunk";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopKind {
    Arm,
    Attach,
    Quit,
    Restart,
    BotRunEnds,
}

#[derive(Debug)]
pub enum Command {
    PromptWaits,
    Cancel,
    RecheckPermissions,
    SetMode(PermissionMode, oneshot::Sender<ArmModeOutcome>),
    Stop(StopKind, oneshot::Sender<()>),
    Attach(oneshot::Sender<bool>),
}

pub type Commands = mpsc::UnboundedReceiver<Command>;

struct ArmEntry {
    session: SessionId,
    repo: RepoId,
    agent: String,
    commands: mpsc::UnboundedSender<Command>,
    history: Vec<Value>,
    comeback: Comeback,
    waiting: VecDeque<QueuedPrompt>,
    mode: Option<ArmMode>,
    model: Option<ArmModel>,
    in_turn: bool,
    waits_for: Option<ArmId>,
    waits_for_fetch: bool,
    is_on_hold: bool,
    starts_again: bool,
}

pub struct Restored<'a> {
    pub session: &'a SessionId,
    pub repo: &'a RepoId,
    pub agent: &'a str,
    pub arm: &'a ArmId,
    pub queue: Vec<Queued>,
    pub new_prompt: Option<Queued>,
    pub has_failed: bool,
}

#[derive(Debug, Default)]
pub struct Failed {
    pub queue: Vec<QueuedPrompt>,
    pub lets_others_go_on: bool,
}

struct Kept {
    session: SessionId,
    history: Vec<Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveState {
    pub mode: Option<ArmMode>,
    pub model: Option<ArmModel>,
    pub paused: Option<ArmPause>,
    pub in_turn: bool,
    pub waits_for: Option<ArmId>,
    pub waits_for_fetch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastWork {
    pub session: SessionId,
    pub repo: RepoId,
    pub agent: String,
    pub steps: Vec<String>,
}

#[derive(Default)]
struct Registry {
    arms: BTreeMap<ArmId, ArmEntry>,
    ended: BTreeMap<ArmId, LastWork>,
    kept: BTreeMap<ArmId, Kept>,
    permissions: Permissions,
    pauses: BTreeMap<String, PauseQueue>,
    attached: BTreeMap<ArmId, Lock>,
    call_order: CallOrder,
    last_arm: u64,
}

#[derive(Default)]
pub struct Arms {
    registry: Mutex<Registry>,
    write_locks: WriteLocks,
    attaches: Notify,
    last_saves: Notify,
    unlocked: watch::Sender<()>,
}

impl Arms {
    pub fn add(&self, session: &SessionId, repo: &RepoId, agent: &str) -> (ArmId, Commands) {
        let mut registry = self.registry();
        registry.last_arm += 1;
        let arm = ArmId(format!("{agent}-{}", registry.last_arm));
        let received = registry.insert(&arm, session, repo, agent);
        (arm, received)
    }

    pub fn restore(&self, restored: Restored) -> Result<Commands, RpcError> {
        let mut registry = self.registry();
        registry.refuse_attached(restored.arm)?;
        let received = registry.insert(
            restored.arm,
            restored.session,
            restored.repo,
            restored.agent,
        );
        let kept = registry.kept.remove(restored.arm).map(|kept| kept.history);
        let queue: Vec<QueuedPrompt> = restored
            .queue
            .iter()
            .chain(&restored.new_prompt)
            .map(|queued| queued.prompt.clone())
            .collect();
        let (comeback, mut history) = Comeback::new(restored.queue, kept);
        history.extend(restored.new_prompt.and_then(|new| new.shown));
        if let Some(entry) = registry.arms.get_mut(restored.arm) {
            entry.history = history;
            entry.comeback = comeback;
            entry.starts_again = restored.has_failed;
        }
        for prompt in queue {
            registry.submit(restored.agent, restored.arm, prompt);
        }
        Ok(received)
    }

    pub fn fail(&self, arm: &ArmId, retry: Option<QueuedPrompt>) -> Option<Failed> {
        let mut registry = self.registry();
        let queue = registry.queue_of(arm)?;
        let entry = registry.take_out(arm)?;
        registry.kept.insert(
            arm.clone(),
            Kept {
                session: entry.session,
                history: entry.history,
            },
        );
        Some(Failed {
            queue: retry.into_iter().chain(queue).collect(),
            lets_others_go_on: registry.forget_prompts(&entry.agent, arm),
        })
    }

    pub fn keep_history(&self, arm: &ArmId) {
        let mut registry = self.registry();
        let Registry { arms, kept, .. } = &mut *registry;
        if let Some(entry) = arms.get_mut(arm) {
            let thread = Kept {
                session: entry.session.clone(),
                history: std::mem::take(&mut entry.history),
            };
            kept.insert(arm.clone(), thread);
        }
    }

    pub fn forget_history(&self, arm: &ArmId) {
        let mut registry = self.registry();
        registry.kept.remove(arm);
        registry.call_order.forget(arm);
    }

    pub fn forget_histories_of(&self, session: &SessionId) {
        let mut registry = self.registry();
        let Registry {
            kept, call_order, ..
        } = &mut *registry;
        let forgotten = kept.extract_if(.., |_, kept| kept.session == *session);
        forgotten.for_each(|(arm, _)| call_order.forget(&arm));
    }

    pub fn number_after<'a>(&self, arms: impl Iterator<Item = &'a ArmId>) {
        let highest = arms.filter_map(arm_number).max().unwrap_or(0);
        let mut registry = self.registry();
        registry.last_arm = registry.last_arm.max(highest);
    }

    pub fn is_running(&self, arm: &ArmId) -> bool {
        self.registry().arms.contains_key(arm)
    }

    fn write_locks(&self) -> &WriteLocks {
        &self.write_locks
    }

    pub fn queue_of(&self, arm: &ArmId) -> Option<Vec<QueuedPrompt>> {
        self.registry().queue_of(arm)
    }

    pub fn next_prompt(&self, arm: &ArmId) -> Option<QueuedPrompt> {
        let mut registry = self.registry();
        let entry = registry.arms.get_mut(arm)?;
        if entry.is_on_hold {
            return None;
        }
        entry.waiting.pop_front()
    }

    pub fn send_again(&self, arm: &ArmId, prompt: QueuedPrompt) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.waiting.push_front(prompt);
        }
    }

    pub fn hold(&self, arm: &ArmId, prompt: QueuedPrompt) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.waiting.push_front(prompt);
            entry.is_on_hold = true;
        }
    }

    pub fn try_again(&self, arm: &ArmId) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.go_on();
        }
    }

    pub fn has_a_prompt(&self, arm: &ArmId) -> bool {
        self.registry()
            .arms
            .get(arm)
            .is_some_and(|entry| !entry.waiting.is_empty())
    }

    pub fn has_your_prompt(&self, arm: &ArmId) -> bool {
        let registry = self.registry();
        let entry = registry.arms.get(arm);
        entry.is_some_and(|entry| {
            let mut waiting = entry.waiting.iter();
            waiting.any(|prompt| matches!(prompt, QueuedPrompt::Yours(_)))
        })
    }

    pub fn remove(&self, arm: &ArmId) -> bool {
        let mut registry = self.registry();
        let Some(entry) = registry.take_out(arm) else {
            return false;
        };
        registry.call_order.forget(arm);
        registry.forget_prompts(&entry.agent, arm)
    }

    pub fn last_work(&self, arm: &ArmId) -> Option<LastWork> {
        let registry = self.registry();
        let running = registry.arms.get(arm).map(ArmEntry::last_work);
        running.or_else(|| registry.ended.get(arm).cloned())
    }

    pub fn record(&self, arm: &ArmId, update: &Value) {
        let mut registry = self.registry();
        let Registry {
            arms, call_order, ..
        } = &mut *registry;
        if let Some(entry) = arms.get_mut(arm) {
            entry.history.push(update.clone());
            call_order.hear(arm, update);
        }
    }

    pub fn start_of_call(&self, arm: &ArmId, call: &str) -> Option<u64> {
        self.registry().call_order.start_of(arm, call)
    }

    fn record_in_the_thread(&self, arm: &ArmId, update: &Value) -> bool {
        let mut registry = self.registry();
        let Registry { arms, kept, .. } = &mut *registry;
        let live = arms.get_mut(arm).map(|entry| &mut entry.history);
        let thread = live.or_else(|| kept.get_mut(arm).map(|kept| &mut kept.history));
        thread.map(|thread| thread.push(update.clone())).is_some()
    }

    pub fn open_history(&self, arm: &ArmId, opened: Opened, replay: Vec<Value>) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.comeback.open(&mut entry.history, opened, replay);
        }
    }

    pub fn keep_mode(&self, mode: &ArmMode) {
        if let Some(entry) = self.registry().arms.get_mut(&mode.arm) {
            entry.mode = Some(mode.clone());
        }
    }

    pub fn keep_model(&self, model: &ArmModel) {
        if let Some(entry) = self.registry().arms.get_mut(&model.arm) {
            entry.model = Some(model.clone());
        }
    }

    pub fn set_in_turn(&self, arm: &ArmId, in_turn: bool) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.in_turn = in_turn;
            entry.waits_for = None;
        }
    }

    fn set_waits_for(&self, arm: &ArmId, waits_for: Option<ArmId>) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.waits_for = waits_for;
        }
    }

    pub fn set_waits_for_fetch(&self, arm: &ArmId, waits: bool) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.waits_for_fetch = waits;
        }
    }

    pub fn has_started_again(&self, arm: &ArmId) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.starts_again = false;
        }
    }

    pub fn session_states(&self) -> States {
        let registry = self.registry();
        let in_turn = registry
            .arms
            .values()
            .filter(|entry| entry.is_working())
            .map(|entry| &entry.session);
        state::derive(in_turn, registry.permissions.sessions())
    }

    pub fn live_state(&self, arm: &ArmId) -> Option<LiveState> {
        let registry = self.registry();
        let entry = registry.arms.get(arm)?;
        let paused = registry
            .pauses
            .get(&entry.agent)
            .filter(|queue| queue.is_paused())
            .map(|queue| ArmPause {
                agent: entry.agent.clone(),
                until: queue.until_text(),
            });
        Some(LiveState {
            mode: entry.mode.clone(),
            model: entry.model.clone(),
            paused,
            in_turn: entry.in_turn,
            waits_for: entry.waits_for.clone(),
            waits_for_fetch: entry.waits_for_fetch,
        })
    }

    pub fn has_worked(&self, arm: &ArmId) -> bool {
        self.history(arm)
            .map_or(true, |history| comeback::has_agent_work(&history))
    }

    pub fn history(&self, arm: &ArmId) -> Result<Vec<Value>, RpcError> {
        let registry = self.registry();
        let live = registry.arms.get(arm).map(|entry| &entry.history);
        live.or_else(|| registry.kept.get(arm).map(|kept| &kept.history))
            .cloned()
            .ok_or_else(|| arm_not_found(arm))
    }

    pub fn send(&self, arm: &ArmId, command: Command) -> Result<(), RpcError> {
        let registry = self.registry();
        let entry = registry.arms.get(arm).ok_or_else(|| arm_not_found(arm))?;
        entry.commands.send(command).map_err(|_| arm_not_found(arm))
    }

    fn submit(&self, arm: &ArmId, prompt: QueuedPrompt, shown: Value) -> Result<(), RpcError> {
        let mut registry = self.registry();
        registry.refuse_attached(arm)?;
        let entry = registry
            .arms
            .get_mut(arm)
            .ok_or_else(|| arm_not_found(arm))?;
        entry.history.push(shown);
        let agent = entry.agent.clone();
        registry.submit(&agent, arm, prompt);
        Ok(())
    }

    fn submit_unseen(&self, arm: &ArmId, prompt: QueuedPrompt) -> Result<(), RpcError> {
        let mut registry = self.registry();
        registry.refuse_attached(arm)?;
        let entry = registry.arms.get(arm).ok_or_else(|| arm_not_found(arm))?;
        let agent = entry.agent.clone();
        registry.submit(&agent, arm, prompt);
        Ok(())
    }

    pub fn in_turn(&self) -> Vec<ArmId> {
        self.select(|entry| entry.in_turn)
    }

    pub fn working(&self) -> Vec<ArmId> {
        self.select(ArmEntry::is_working)
    }

    pub fn of_session(&self, session: &SessionId) -> Vec<ArmId> {
        self.select(|entry| entry.session == *session)
    }

    pub fn of_agent(&self, agent: &str) -> Vec<ArmId> {
        self.select(|entry| entry.agent == agent)
    }

    pub fn all(&self) -> Vec<ArmId> {
        self.select(|_| true)
    }

    pub fn open_permission(
        &self,
        arm: &ArmId,
        request: &RequestPermissionRequest,
        known_values: &[String],
        always_allow: AlwaysAllow,
        reply: Reply,
    ) -> Option<PermissionAsked> {
        let mut registry = self.registry();
        let session = registry.arms.get(arm)?.session.clone();
        Some(
            registry
                .permissions
                .open(arm, &session, request, known_values, always_allow, reply),
        )
    }

    pub fn answer_permission(
        &self,
        permission: &PermissionId,
        option: &str,
    ) -> Result<PermissionClosed, RpcError> {
        self.registry().permissions.answer(permission, option)
    }

    pub fn open_requests(&self, arm: &ArmId) -> Vec<(PermissionId, RequestPermissionRequest)> {
        self.registry().permissions.open_requests(arm)
    }

    pub fn recheck_permissions(&self) {
        for entry in self.registry().arms.values() {
            let _ = entry.commands.send(Command::RecheckPermissions);
        }
    }

    pub fn cancel_permissions(&self, arm: &ArmId) -> Vec<PermissionClosed> {
        self.registry().permissions.cancel_arm(arm)
    }

    pub fn list_permissions(&self, session: Option<&SessionId>) -> Vec<PermissionAsked> {
        self.registry().permissions.list(session)
    }

    pub fn newest_permission(&self, session: &SessionId) -> Option<(String, PermissionAsked)> {
        let registry = self.registry();
        let asked = registry.permissions.list(Some(session)).pop()?;
        let agent = registry.arms.get(&asked.arm)?.agent.clone();
        Some((agent, asked))
    }

    fn select(&self, keep: impl Fn(&ArmEntry) -> bool) -> Vec<ArmId> {
        self.registry()
            .arms
            .iter()
            .filter(|(_, entry)| keep(entry))
            .map(|(arm, _)| arm.clone())
            .collect()
    }

    fn pause(&self, agent: &str, limit: &RateLimit, failed: Waiting) -> Pause {
        let mut registry = self.registry();
        let arm = failed.arm.clone();
        let later = registry
            .arms
            .get_mut(&arm)
            .map(|entry| std::mem::take(&mut entry.waiting))
            .unwrap_or_default();
        let queue = registry.pauses.entry(agent.to_string()).or_default();
        let pause = queue.pause(limit, failed, Instant::now(), OffsetDateTime::now_utc());
        for prompt in later {
            queue.submit(Waiting {
                arm: arm.clone(),
                prompt,
            });
        }
        pause
    }

    fn release_due(&self, agent: &str) -> Release {
        let mut registry = self.registry();
        let Some(queue) = registry.pauses.get_mut(agent) else {
            return Release::Nothing;
        };
        if !queue.is_paused() {
            return Release::Nothing;
        }
        let first = queue.release_due(Instant::now());
        if queue.is_paused() {
            return Release::Nothing;
        }
        if let Some(first) = first {
            registry.deliver(first);
        }
        Release::Resumed
    }

    fn went_on(&self, agent: &str, arm: &ArmId) -> bool {
        self.registry()
            .pauses
            .get_mut(agent)
            .is_some_and(|queue| queue.went_on(arm))
    }

    fn drain_one(&self, agent: &str) -> bool {
        let mut registry = self.registry();
        let next = registry
            .pauses
            .get_mut(agent)
            .and_then(PauseQueue::next_to_drain);
        match next {
            Some(next) => {
                registry.deliver(next);
                true
            }
            None => false,
        }
    }

    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ArmEntry {
    fn go_on(&mut self) {
        self.is_on_hold = false;
        let _ = self.commands.send(Command::PromptWaits);
    }

    fn is_working(&self) -> bool {
        self.in_turn || self.starts_again || self.waits_for_fetch
    }

    fn last_work(&self) -> LastWork {
        LastWork {
            session: self.session.clone(),
            repo: self.repo.clone(),
            agent: self.agent.clone(),
            steps: steps::last(&self.history),
        }
    }
}

impl Registry {
    fn insert(&mut self, arm: &ArmId, session: &SessionId, repo: &RepoId, agent: &str) -> Commands {
        let (commands, received) = mpsc::unbounded_channel();
        let entry = ArmEntry {
            session: session.clone(),
            repo: repo.clone(),
            agent: agent.to_string(),
            commands,
            history: Vec::new(),
            comeback: Comeback::default(),
            waiting: VecDeque::new(),
            mode: None,
            model: None,
            in_turn: false,
            waits_for: None,
            waits_for_fetch: false,
            is_on_hold: false,
            starts_again: false,
        };
        self.ended.remove(arm);
        self.arms.insert(arm.clone(), entry);
        received
    }

    fn take_out(&mut self, arm: &ArmId) -> Option<ArmEntry> {
        let entry = self.arms.remove(arm)?;
        self.ended.insert(arm.clone(), entry.last_work());
        Some(entry)
    }

    fn forget_prompts(&mut self, agent: &str, arm: &ArmId) -> bool {
        self.pauses
            .get_mut(agent)
            .is_some_and(|queue| queue.forget(arm))
    }

    fn queue_of(&self, arm: &ArmId) -> Option<Vec<QueuedPrompt>> {
        let entry = self.arms.get(arm)?;
        let paused = self
            .pauses
            .get(&entry.agent)
            .map(|queue| queue.prompts_of(arm))
            .unwrap_or_default();
        Some(entry.waiting.iter().cloned().chain(paused).collect())
    }

    fn submit(&mut self, agent: &str, arm: &ArmId, prompt: QueuedPrompt) {
        let waiting = Waiting {
            arm: arm.clone(),
            prompt,
        };
        let queue = self.pauses.entry(agent.to_string()).or_default();
        if let Some(cleared) = queue.submit(waiting) {
            self.deliver(cleared);
        }
    }

    fn deliver(&mut self, waiting: Waiting) {
        if let Some(entry) = self.arms.get_mut(&waiting.arm) {
            entry.waiting.push_back(waiting.prompt);
            entry.go_on();
        }
    }
}

fn arm_number(arm: &ArmId) -> Option<u64> {
    arm.0.rsplit_once('-')?.1.parse().ok()
}

enum Release {
    Nothing,
    Resumed,
}

pub fn shown_prompt(daemon: &Daemon, prompt: &str) -> Value {
    let shown = json!({
        "sessionUpdate": YOUR_MESSAGE,
        "content": {"type": "text", "text": your_words(prompt)},
    });
    redact_shown(shown, &daemon.secret_values())
}

pub fn queued(daemon: &Daemon, prompt: QueuedPrompt) -> Queued {
    let shown = prompt.yours().map(|text| shown_prompt(daemon, text));
    Queued { prompt, shown }
}

pub fn arm_not_found(arm: &ArmId) -> RpcError {
    RpcError::not_found("arm", &arm.0)
}

pub fn submit_takos(
    daemon: &Daemon,
    arm: &ArmId,
    text: String,
    for_a_new_agent_session: String,
) -> Result<(), RpcError> {
    let prompt = QueuedPrompt::Tako {
        tako: text,
        prompt: Some(for_a_new_agent_session),
    };
    daemon.arms().submit_unseen(arm, prompt)?;
    daemon.save_arm_queue(arm);
    Ok(())
}

pub fn submit_yours(daemon: &Daemon, arm: &ArmId, prompt: String) -> Result<Value, RpcError> {
    let shown = shown_prompt(daemon, &prompt);
    let prompt = QueuedPrompt::Yours(prompt);
    daemon.arms().submit(arm, prompt, shown.clone())?;
    daemon.save_arm_queue(arm);
    Ok(shown)
}

fn waits_for(daemon: &Daemon, arm: &ArmId, waits_for: Option<ArmId>) {
    daemon.arms().set_waits_for(arm, waits_for.clone());
    let waits = ArmWaits {
        arm: arm.clone(),
        waits_for,
    };
    daemon.notify_apps(method::ARM_WAITS, waits);
}

fn add_line(daemon: &Daemon, arm: &ArmId, update: Value) {
    daemon.arms().record(arm, &update);
    let update = ArmUpdate {
        arm: arm.clone(),
        update,
    };
    daemon.notify_apps(method::ARM_UPDATE, update);
}

pub fn say_a_folder_was_added(daemon: &Daemon, file: &SessionFile, folder: &Path) {
    let line = FolderAddedUpdate {
        folder: folder.to_path_buf(),
    };
    say_in_every_thread(daemon, file, &line.to_update());
}

pub fn say_it_is_saved(daemon: &Daemon, file: &SessionFile, folder: &Path) {
    let line = SavedAsAFolderUpdate {
        folder: folder.to_path_buf(),
    };
    say_in_every_thread(daemon, file, &line.to_update());
}

fn say_in_every_thread(daemon: &Daemon, file: &SessionFile, line: &Value) {
    for record in &file.arms {
        let update = line.clone();
        if daemon.arms().record_in_the_thread(&record.arm, &update) {
            let arm = record.arm.clone();
            daemon.notify_apps(method::ARM_UPDATE, ArmUpdate { arm, update });
        }
    }
}

fn save_queues(daemon: &Daemon, agent: &str) {
    for arm in daemon.arms().of_agent(agent) {
        daemon.save_arm_queue(&arm);
    }
}

pub fn rate_limited(daemon: &Arc<Daemon>, agent: &str, limit: &RateLimit, failed: Waiting) {
    let pause = daemon.arms().pause(agent, limit, failed);
    save_queues(daemon, agent);
    for arm in daemon.arms().of_agent(agent) {
        let paused = ArmPaused {
            arm,
            agent: agent.to_string(),
            until: pause.until_text.clone(),
        };
        daemon.notify_apps(method::ARM_PAUSED, paused);
    }
    let daemon = Arc::clone(daemon);
    let agent = agent.to_string();
    tokio::spawn(async move {
        sleep_until(pause.until).await;
        release(&daemon, &agent);
    });
}

fn release(daemon: &Arc<Daemon>, agent: &str) {
    if let Release::Nothing = daemon.arms().release_due(agent) {
        return;
    }
    save_queues(daemon, agent);
    for arm in daemon.arms().of_agent(agent) {
        daemon.notify_apps(method::ARM_RESUMED, ArmParams { arm });
    }
}

pub fn went_on(daemon: &Arc<Daemon>, agent: &str, arm: &ArmId) {
    if daemon.arms().went_on(agent, arm) {
        drain(daemon, agent);
    }
}

fn drain(daemon: &Arc<Daemon>, agent: &str) {
    let daemon = Arc::clone(daemon);
    let agent = agent.to_string();
    tokio::spawn(async move {
        loop {
            sleep(DRAIN_GAP).await;
            if !daemon.arms().drain_one(&agent) {
                return;
            }
            save_queues(&daemon, &agent);
        }
    });
}

#[cfg(test)]
mod tests {
    use agent_client_protocol::v1::schema::{
        PermissionOption, PermissionOptionKind, ToolCallUpdate, ToolCallUpdateFields,
    };
    use tako_protocol::types::SessionState;

    use super::*;

    #[test]
    fn new_arm_numbers_go_past_the_arms_in_session_files() {
        let arms = Arms::default();
        let saved = [
            ArmId("claude-code-4".to_string()),
            ArmId("codex-2".to_string()),
        ];
        arms.number_after(saved.iter());
        let (arm, _commands) = arms.add(&api(), &api_repo(), "codex");
        assert_eq!(arm.0, "codex-5");
    }

    fn api() -> SessionId {
        SessionId("api".to_string())
    }

    fn api_repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    #[test]
    fn an_ended_arm_keeps_its_last_work() {
        let arms = Arms::default();
        let (arm, _commands) = arms.add(&api(), &api_repo(), "codex");
        let update = json!({"sessionUpdate": "tool_call", "toolCallId": "1", "title": "Read a.ts"});
        arms.record(&arm, &update);
        let expected = LastWork {
            session: api(),
            repo: api_repo(),
            agent: "codex".to_string(),
            steps: vec!["Read a.ts".to_string()],
        };
        assert_eq!(arms.last_work(&arm), Some(expected.clone()));
        arms.remove(&arm);
        assert!(!arms.is_running(&arm));
        assert_eq!(arms.last_work(&arm), Some(expected));
        assert_eq!(arms.last_work(&ArmId("codex-9".to_string())), None);
    }

    fn yours(prompt: &str) -> QueuedPrompt {
        QueuedPrompt::Yours(prompt.to_string())
    }

    fn waiting(arm: &ArmId, prompt: &str) -> Waiting {
        Waiting {
            arm: arm.clone(),
            prompt: yours(prompt),
        }
    }

    #[test]
    fn an_arm_that_ends_while_it_waits_for_a_limit_doesnt_block_the_others() {
        let arms = Arms::default();
        let (ended, _ended_commands) = arms.add(&api(), &api_repo(), "codex");
        let (other, mut commands) = arms.add(&api(), &api_repo(), "codex");
        let first = waiting(&ended, "Fix the bug");
        arms.pause("codex", &over_at_once(), first);
        arms.submit(&other, yours("Add a test"), Value::Null)
            .unwrap();
        arms.remove(&ended);
        arms.release_due("codex");
        assert!(matches!(commands.try_recv(), Ok(Command::PromptWaits)));
        assert_eq!(arms.next_prompt(&other), Some(yours("Add a test")));
    }

    #[test]
    fn an_arm_that_ends_in_the_first_turn_after_a_limit_lets_the_others_go_on() {
        let arms = Arms::default();
        let (ended, _ended_commands) = arms.add(&api(), &api_repo(), "codex");
        let (other, mut commands) = arms.add(&api(), &api_repo(), "codex");
        let first = waiting(&ended, "Fix the bug");
        arms.pause("codex", &over_at_once(), first);
        arms.submit(&other, yours("Add a test"), Value::Null)
            .unwrap();
        arms.release_due("codex");
        arms.remove(&ended);
        assert!(arms.drain_one("codex"));
        assert!(matches!(commands.try_recv(), Ok(Command::PromptWaits)));
        assert_eq!(arms.next_prompt(&other), Some(yours("Add a test")));
    }

    #[test]
    fn a_failed_arm_keeps_every_prompt_in_order_and_its_history() {
        let arms = Arms::default();
        let (arm, _commands) = arms.add(&api(), &api_repo(), "codex");
        arms.submit(&arm, yours("Add a test"), json!("Add a test"))
            .unwrap();
        arms.pause("codex", &over_at_once(), waiting(&arm, "Fix the bug"));
        arms.submit(&arm, yours("Write the docs"), json!("Write the docs"))
            .unwrap();
        let retry = yours("Read the code").sent_again();
        let failed = arms.fail(&arm, Some(retry.clone())).unwrap();
        assert_eq!(
            failed.queue,
            [
                retry,
                yours("Fix the bug"),
                yours("Add a test"),
                yours("Write the docs"),
            ]
        );
        assert!(!arms.is_running(&arm));
        assert_eq!(
            arms.history(&arm).unwrap(),
            [json!("Add a test"), json!("Write the docs")]
        );
        arms.forget_histories_of(&api());
        assert!(arms.history(&arm).is_err());
    }

    #[test]
    fn a_kept_history_outlives_its_arm() {
        let arms = Arms::default();
        let (arm, _commands) = arms.add(&api(), &api_repo(), "codex");
        arms.record(&arm, &json!("It races."));
        arms.keep_history(&arm);
        arms.remove(&arm);
        assert_eq!(arms.history(&arm).unwrap(), [json!("It races.")]);
        arms.forget_histories_of(&api());
        assert!(arms.history(&arm).is_err());
    }

    #[test]
    fn calls_of_all_arms_keep_the_order_they_started_in() {
        let arms = Arms::default();
        let (first, _first_commands) = arms.add(&api(), &api_repo(), "codex");
        let (second, _second_commands) = arms.add(&api(), &api_repo(), "codex");
        let call = |id: &str| json!({ "sessionUpdate": "tool_call", "toolCallId": id });
        for (arm, id) in [
            (&second, "1"),
            (&first, "1"),
            (&second, "2"),
            (&second, "1"),
        ] {
            arms.record(arm, &call(id));
        }
        let start = |arm: &ArmId, id: &str| arms.start_of_call(arm, id);
        assert!(start(&second, "1") < start(&first, "1"));
        assert!(start(&first, "1") < start(&second, "2"));
        assert_eq!(start(&first, "2"), None);
        arms.remove(&first);
        assert_eq!(start(&first, "1"), None);
        arms.fail(&second, None);
        assert!(start(&second, "2").is_some());
        arms.forget_histories_of(&api());
        assert_eq!(start(&second, "2"), None);
    }

    #[test]
    fn an_arm_works_from_the_moment_it_starts_again() {
        let arms = Arms::default();
        let arm = ArmId("codex-1".to_string());
        let restored = Restored {
            session: &api(),
            repo: &api_repo(),
            agent: "codex",
            arm: &arm,
            queue: Vec::new(),
            new_prompt: None,
            has_failed: true,
        };
        let _commands = arms.restore(restored).unwrap();
        assert_eq!(arms.working(), std::slice::from_ref(&arm));
        assert!(arms.in_turn().is_empty());
        arms.has_started_again(&arm);
        assert!(arms.working().is_empty());
    }

    fn over_at_once() -> RateLimit {
        RateLimit::ResetsAt {
            at: OffsetDateTime::UNIX_EPOCH,
            text: "1970-01-01T00:00:00Z".to_string(),
        }
    }

    fn ask(arms: &Arms, arm: &ArmId) -> PermissionAsked {
        let tool_call = ToolCallUpdate::new("edit-1", ToolCallUpdateFields::new());
        let options = vec![PermissionOption::new(
            "allow-once",
            "Yes",
            PermissionOptionKind::AllowOnce,
        )];
        let request = RequestPermissionRequest::new("s", tool_call, options);
        let reply: Reply = Box::new(|_| {});
        arms.open_permission(arm, &request, &[], AlwaysAllow::default(), reply)
            .unwrap()
    }

    #[test]
    fn a_session_moves_through_running_needs_you_and_done() {
        let arms = Arms::default();
        let (arm, _commands) = arms.add(&api(), &api_repo(), "codex");
        assert_eq!(
            state::of(&arms.session_states(), &api()).state,
            SessionState::Done
        );
        arms.set_in_turn(&arm, true);
        assert_eq!(
            state::of(&arms.session_states(), &api()).state,
            SessionState::Running
        );
        let asked = ask(&arms, &arm);
        assert_eq!(
            state::of(&arms.session_states(), &api()).state,
            SessionState::NeedsYou
        );
        arms.answer_permission(&asked.permission, "allow-once")
            .unwrap();
        assert_eq!(
            state::of(&arms.session_states(), &api()).state,
            SessionState::Running
        );
        arms.set_in_turn(&arm, false);
        assert_eq!(
            state::of(&arms.session_states(), &api()).state,
            SessionState::Done
        );
    }
}
