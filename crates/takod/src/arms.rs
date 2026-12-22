pub mod attach;
pub mod batch;
pub mod failure;
pub mod gate;
pub mod model;
pub mod modes;
pub mod pause;
pub mod permissions;
pub mod queued;
pub mod redaction;
pub mod runner;
pub mod signed_out;
pub mod temp;
pub mod workplace;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use agent_client_protocol::v1::schema::RequestPermissionRequest;
use serde_json::{Value, json};
use tako_protocol::RpcError;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::{ArmId, ArmParams, ArmPaused};
use tako_protocol::method;
use tako_protocol::mode::{ArmMode, ArmModeOutcome};
use tako_protocol::model::ArmModel;
use tako_protocol::permission::{PermissionAsked, PermissionClosed, PermissionId};
use tako_protocol::session::ArmPause;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use time::OffsetDateTime;
use tokio::sync::{Mutex as TurnLock, mpsc, oneshot};
use tokio::time::{Instant, sleep, sleep_until};

use self::pause::{DRAIN_GAP, Pause, PauseQueue, RateLimit, Waiting};
use self::permissions::{AlwaysAllow, Permissions, Reply};
use self::queued::QueuedPrompt;
use self::redaction::redact_shown;
use crate::ask::steps;
use crate::clients::ConnectionId;
use crate::daemon::Daemon;
use crate::sessions::state::{self, States};

const YOUR_MESSAGE: &str = "user_message_chunk";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopKind {
    Arm,
    Attach,
    Quit,
}

#[derive(Debug)]
pub enum Command {
    Prompt(QueuedPrompt),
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
    mode: Option<ArmMode>,
    model: Option<ArmModel>,
    in_turn: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveState {
    pub mode: Option<ArmMode>,
    pub model: Option<ArmModel>,
    pub paused: Option<ArmPause>,
    pub in_turn: bool,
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
    permissions: Permissions,
    pauses: BTreeMap<String, PauseQueue>,
    turn_locks: BTreeMap<PathBuf, Arc<TurnLock<()>>>,
    attached: BTreeMap<ArmId, ConnectionId>,
    last_arm: u64,
}

#[derive(Default)]
pub struct Arms {
    registry: Mutex<Registry>,
}

impl Arms {
    pub fn add(&self, session: &SessionId, repo: &RepoId, agent: &str) -> (ArmId, Commands) {
        let mut registry = self.registry();
        registry.last_arm += 1;
        let arm = ArmId(format!("{agent}-{}", registry.last_arm));
        let received = registry.insert(&arm, session, repo, agent);
        (arm, received)
    }

    pub fn add_restored(
        &self,
        session: &SessionId,
        repo: &RepoId,
        agent: &str,
        arm: &ArmId,
    ) -> Option<Commands> {
        let mut registry = self.registry();
        if registry.arms.contains_key(arm) {
            return None;
        }
        Some(registry.insert(arm, session, repo, agent))
    }

    pub fn number_after<'a>(&self, arms: impl Iterator<Item = &'a ArmId>) {
        let highest = arms.filter_map(arm_number).max().unwrap_or(0);
        let mut registry = self.registry();
        registry.last_arm = registry.last_arm.max(highest);
    }

    pub fn is_running(&self, arm: &ArmId) -> bool {
        self.registry().arms.contains_key(arm)
    }

    pub fn turn_lock(&self, worktree: &Path) -> Arc<TurnLock<()>> {
        let mut registry = self.registry();
        let lock = registry
            .turn_locks
            .entry(worktree.to_path_buf())
            .or_default();
        Arc::clone(lock)
    }

    pub fn queued_prompts(&self, agent: &str, arm: &ArmId) -> Vec<QueuedPrompt> {
        self.registry()
            .pauses
            .get(agent)
            .map(|queue| queue.prompts_of(arm))
            .unwrap_or_default()
    }

    pub fn remove(&self, arm: &ArmId) -> bool {
        let mut registry = self.registry();
        let Some(entry) = registry.arms.remove(arm) else {
            return false;
        };
        registry.ended.insert(arm.clone(), entry.last_work());
        registry
            .pauses
            .get_mut(&entry.agent)
            .is_some_and(|queue| queue.forget(arm))
    }

    pub fn last_work(&self, arm: &ArmId) -> Option<LastWork> {
        let registry = self.registry();
        let running = registry.arms.get(arm).map(ArmEntry::last_work);
        running.or_else(|| registry.ended.get(arm).cloned())
    }

    pub fn record(&self, arm: &ArmId, update: &Value) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.history.push(update.clone());
        }
    }

    pub fn put_replay_first(&self, arm: &ArmId, replay: Vec<Value>) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.history.splice(0..0, replay);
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
        }
    }

    pub fn session_states(&self) -> States {
        let registry = self.registry();
        let in_turn = registry
            .arms
            .values()
            .filter(|entry| entry.in_turn)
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
        })
    }

    pub fn history(&self, arm: &ArmId) -> Result<Vec<Value>, RpcError> {
        let registry = self.registry();
        let entry = registry.arms.get(arm).ok_or_else(|| arm_not_found(arm))?;
        Ok(entry.history.clone())
    }

    pub fn send(&self, arm: &ArmId, command: Command) -> Result<(), RpcError> {
        let registry = self.registry();
        let entry = registry.arms.get(arm).ok_or_else(|| arm_not_found(arm))?;
        entry.commands.send(command).map_err(|_| arm_not_found(arm))
    }

    fn submit(
        &self,
        arm: &ArmId,
        prompt: QueuedPrompt,
        shown: Option<Value>,
    ) -> Result<String, RpcError> {
        let mut registry = self.registry();
        registry.refuse_attached(arm)?;
        let entry = registry
            .arms
            .get_mut(arm)
            .ok_or_else(|| arm_not_found(arm))?;
        entry.history.extend(shown);
        let agent = entry.agent.clone();
        let waiting = Waiting {
            arm: arm.clone(),
            prompt,
        };
        let cleared = registry
            .pauses
            .entry(agent.clone())
            .or_default()
            .submit(waiting);
        if let Some(cleared) = cleared {
            deliver(&registry, cleared);
        }
        Ok(agent)
    }

    pub fn in_turn(&self) -> Vec<ArmId> {
        self.select(|entry| entry.in_turn)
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

    fn select(&self, keep: impl Fn(&ArmEntry) -> bool) -> Vec<ArmId> {
        self.registry()
            .arms
            .iter()
            .filter(|(_, entry)| keep(entry))
            .map(|(arm, _)| arm.clone())
            .collect()
    }

    fn pause(&self, agent: &str, limit: &RateLimit, failed: Waiting, later: Vec<Waiting>) -> Pause {
        let mut registry = self.registry();
        let queue = registry.pauses.entry(agent.to_string()).or_default();
        let pause = queue.pause(limit, failed, Instant::now(), OffsetDateTime::now_utc());
        for waiting in later {
            queue.submit(waiting);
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
            deliver(&registry, first);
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
                deliver(&registry, next);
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
            mode: None,
            model: None,
            in_turn: false,
        };
        self.ended.remove(arm);
        self.arms.insert(arm.clone(), entry);
        received
    }
}

fn arm_number(arm: &ArmId) -> Option<u64> {
    arm.0.rsplit_once('-')?.1.parse().ok()
}

enum Release {
    Nothing,
    Resumed,
}

fn shown_prompt(daemon: &Daemon, prompt: &str) -> Value {
    let shown = json!({
        "sessionUpdate": YOUR_MESSAGE,
        "content": {"type": "text", "text": prompt},
    });
    redact_shown(shown, &daemon.secret_values())
}

fn with_resent(mut replay: Vec<Value>, resent: Value) -> Vec<Value> {
    let last_of_yours = replay
        .iter()
        .rfind(|update| update["sessionUpdate"] == YOUR_MESSAGE);
    let has_it =
        last_of_yours.is_some_and(|last| last["content"]["text"] == resent["content"]["text"]);
    if !has_it {
        replay.push(resent);
    }
    replay
}

fn deliver(registry: &Registry, waiting: Waiting) {
    if let Some(entry) = registry.arms.get(&waiting.arm) {
        let _ = entry.commands.send(Command::Prompt(waiting.prompt));
    }
}

fn arm_not_found(arm: &ArmId) -> RpcError {
    RpcError::not_found("arm", &arm.0)
}

pub fn submit_saved(daemon: &Daemon, arm: &ArmId, prompt: QueuedPrompt) -> Result<(), RpcError> {
    if let QueuedPrompt::Yours(text) = prompt {
        return submit_yours(daemon, arm, text).map(drop);
    }
    let agent = daemon.arms().submit(arm, prompt, None)?;
    save_queues(daemon, &agent);
    Ok(())
}

pub fn submit_yours(daemon: &Daemon, arm: &ArmId, prompt: String) -> Result<Value, RpcError> {
    let shown = shown_prompt(daemon, &prompt);
    let prompt = QueuedPrompt::Yours(prompt);
    let agent = daemon.arms().submit(arm, prompt, Some(shown.clone()))?;
    save_queues(daemon, &agent);
    Ok(shown)
}

pub fn save_queues(daemon: &Daemon, agent: &str) {
    for arm in daemon.arms().of_agent(agent) {
        let prompts = daemon.arms().queued_prompts(agent, &arm);
        daemon.set_arm_queue(&arm, prompts);
    }
}

pub fn rate_limited(
    daemon: &Arc<Daemon>,
    agent: &str,
    limit: &RateLimit,
    failed: Waiting,
    later: Vec<Waiting>,
) {
    let pause = daemon.arms().pause(agent, limit, failed, later);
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
        arms.pause("codex", &over_at_once(), first, Vec::new());
        arms.submit(&other, yours("Add a test"), None).unwrap();
        arms.remove(&ended);
        arms.release_due("codex");
        assert!(matches!(
            commands.try_recv(),
            Ok(Command::Prompt(prompt)) if prompt == yours("Add a test")
        ));
    }

    #[test]
    fn an_arm_that_ends_in_the_first_turn_after_a_limit_lets_the_others_go_on() {
        let arms = Arms::default();
        let (ended, _ended_commands) = arms.add(&api(), &api_repo(), "codex");
        let (other, mut commands) = arms.add(&api(), &api_repo(), "codex");
        let first = waiting(&ended, "Fix the bug");
        arms.pause("codex", &over_at_once(), first, Vec::new());
        arms.submit(&other, yours("Add a test"), None).unwrap();
        arms.release_due("codex");
        arms.remove(&ended);
        assert!(arms.drain_one("codex"));
        assert!(matches!(
            commands.try_recv(),
            Ok(Command::Prompt(prompt)) if prompt == yours("Add a test")
        ));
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
