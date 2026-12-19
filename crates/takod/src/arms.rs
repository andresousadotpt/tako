pub mod batch;
pub mod pause;
pub mod permissions;
pub mod runner;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use agent_client_protocol::v1::schema::RequestPermissionRequest;
use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::arm::{ArmId, ArmParams, ArmPaused};
use tako_protocol::method;
use tako_protocol::permission::{PermissionAsked, PermissionClosed, PermissionId};
use tako_protocol::types::SessionId;
use time::OffsetDateTime;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep, sleep_until};

use self::pause::{DRAIN_GAP, Pause, PauseQueue, RateLimit, Waiting};
use self::permissions::{Permissions, Reply};
use crate::daemon::Daemon;

#[derive(Debug)]
pub enum Command {
    Prompt(String),
    Cancel,
    Stop(oneshot::Sender<()>),
}

pub type Commands = mpsc::UnboundedReceiver<Command>;

struct ArmEntry {
    session: SessionId,
    agent: String,
    commands: mpsc::UnboundedSender<Command>,
    history: Vec<Value>,
}

#[derive(Default)]
struct Registry {
    arms: BTreeMap<ArmId, ArmEntry>,
    permissions: Permissions,
    pauses: BTreeMap<String, PauseQueue>,
    last_arm: u64,
}

#[derive(Default)]
pub struct Arms {
    registry: Mutex<Registry>,
}

impl Arms {
    pub fn add(&self, session: &SessionId, agent: &str) -> (ArmId, Commands) {
        let mut registry = self.registry();
        registry.last_arm += 1;
        let arm = ArmId(format!("{agent}-{}", registry.last_arm));
        let (commands, received) = mpsc::unbounded_channel();
        let entry = ArmEntry {
            session: session.clone(),
            agent: agent.to_string(),
            commands,
            history: Vec::new(),
        };
        registry.arms.insert(arm.clone(), entry);
        (arm, received)
    }

    pub fn remove(&self, arm: &ArmId) {
        self.registry().arms.remove(arm);
    }

    pub fn record(&self, arm: &ArmId, update: &Value) {
        if let Some(entry) = self.registry().arms.get_mut(arm) {
            entry.history.push(update.clone());
        }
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

    pub fn submit(&self, arm: &ArmId, prompt: String) -> Result<(), RpcError> {
        let mut registry = self.registry();
        let agent = registry
            .arms
            .get(arm)
            .map(|entry| entry.agent.clone())
            .ok_or_else(|| arm_not_found(arm))?;
        let waiting = Waiting {
            arm: arm.clone(),
            prompt,
        };
        let cleared = registry.pauses.entry(agent).or_default().submit(waiting);
        if let Some(cleared) = cleared {
            deliver(&registry, cleared);
        }
        Ok(())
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
        reply: Reply,
    ) -> Option<PermissionAsked> {
        let mut registry = self.registry();
        let session = registry.arms.get(arm)?.session.clone();
        Some(registry.permissions.open(arm, &session, request, reply))
    }

    pub fn answer_permission(
        &self,
        permission: &PermissionId,
        option: &str,
    ) -> Result<PermissionClosed, RpcError> {
        self.registry().permissions.answer(permission, option)
    }

    pub fn cancel_permissions(&self, arm: &ArmId) -> Vec<PermissionClosed> {
        self.registry().permissions.cancel_arm(arm)
    }

    pub fn list_permissions(&self, session: &SessionId) -> Vec<PermissionAsked> {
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

    fn forget(&self, agent: &str, arm: &ArmId) -> bool {
        self.registry()
            .pauses
            .get_mut(agent)
            .is_some_and(|queue| queue.forget(arm))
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

enum Release {
    Nothing,
    Resumed,
}

fn deliver(registry: &Registry, waiting: Waiting) {
    if let Some(entry) = registry.arms.get(&waiting.arm) {
        let _ = entry.commands.send(Command::Prompt(waiting.prompt));
    }
}

fn arm_not_found(arm: &ArmId) -> RpcError {
    RpcError::not_found("arm", &arm.0)
}

pub fn rate_limited(
    daemon: &Arc<Daemon>,
    agent: &str,
    limit: &RateLimit,
    failed: Waiting,
    later: Vec<Waiting>,
) {
    let pause = daemon.arms().pause(agent, limit, failed, later);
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
    for arm in daemon.arms().of_agent(agent) {
        daemon.notify_apps(method::ARM_RESUMED, ArmParams { arm });
    }
}

pub fn went_on(daemon: &Arc<Daemon>, agent: &str, arm: &ArmId) {
    if daemon.arms().went_on(agent, arm) {
        drain(daemon, agent);
    }
}

pub fn forget(daemon: &Arc<Daemon>, agent: &str, arm: &ArmId) {
    if daemon.arms().forget(agent, arm) {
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
        }
    });
}
