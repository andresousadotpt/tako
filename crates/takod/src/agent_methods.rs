use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::agent::{Agent, AgentListResult, AgentState};
use tako_protocol::method;
use tako_protocol::types::Empty;
use tokio::task::JoinHandle;

use crate::agents::adapter::{self, FetchError};
use crate::agents::env::AgentEnv;
use crate::agents::load::Loaded;
use crate::agents::profile::{NpmStart, Start};
use crate::agents::start::NotReady;
use crate::agents::{Agents, Snapshot};
use crate::daemon::Daemon;
use crate::params::field;
use crate::trust_methods;

const WAITS_FOR_THE_FIRST_READ: Duration = Duration::from_secs(3);
const WAITS_IN_A_CALL: Duration = Duration::from_secs(5);

pub fn start(daemon: &Arc<Daemon>) {
    daemon.agents().reload();
    read_your_path_in_the_background(daemon);
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        tokio::time::sleep(WAITS_FOR_THE_FIRST_READ).await;
        let until_then = AgentEnv::without_your_shell(&daemon.config().agent_env);
        daemon.agents().use_until_the_first_read(until_then);
    });
}

pub async fn read_your_path_again(daemon: &Arc<Daemon>) -> AgentEnv {
    let setup = daemon.config().agent_env.clone();
    let read = daemon.agents().read_your_path(setup).await;
    if read.has_changed {
        for snapshot in daemon.agents().snapshots() {
            tokio::spawn(announce_by_name(Arc::clone(daemon), snapshot.name));
        }
    }
    read.env
}

fn read_your_path_in_the_background(daemon: &Arc<Daemon>) -> JoinHandle<AgentEnv> {
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move { read_your_path_again(&daemon).await })
}

pub async fn read_your_path_in_a_call(daemon: &Arc<Daemon>) -> AgentEnv {
    let reading = read_your_path_in_the_background(daemon);
    match tokio::time::timeout(WAITS_IN_A_CALL, reading).await {
        Ok(Ok(env)) => env,
        Ok(Err(_)) | Err(_) => daemon.agents().env().await,
    }
}

async fn announce_by_name(daemon: Arc<Daemon>, name: String) {
    announce(&daemon, &name).await;
}

pub fn reload(daemon: &Arc<Daemon>) {
    let changed = daemon.agents().reload();
    if changed.is_empty() {
        return;
    }
    trust_methods::check_known(daemon);
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move {
        for name in changed {
            announce(&daemon, &name).await;
        }
    });
}

pub async fn list(daemon: Arc<Daemon>) -> Result<AgentListResult, RpcError> {
    let env = daemon.agents().env().await;
    if env.lacks_your_shells_path {
        read_your_path_in_the_background(&daemon);
    }
    let snapshots = daemon.agents().snapshots();
    let agents =
        tokio::task::spawn_blocking(move || describe_all(daemon.agents(), &snapshots, &env))
            .await
            .map_err(|error| RpcError::internal(error.to_string()))?;
    Ok(AgentListResult { agents })
}

fn describe_all(agents: &Agents, snapshots: &[Snapshot], env: &AgentEnv) -> Vec<Agent> {
    thread::scope(|scope| {
        let handles: Vec<_> = snapshots
            .iter()
            .map(|snapshot| scope.spawn(move || agents.describe(snapshot, env)))
            .collect();
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    })
}

pub async fn fetch(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let name: String = field(params.as_ref(), "agent")?;
    let snapshot = daemon
        .agents()
        .snapshot(&name)
        .ok_or_else(|| RpcError::not_found("agent", &name))?;
    let Some((npm, lock)) = npm_parts(&snapshot.loaded) else {
        announce(&daemon, &name).await;
        return Ok(Empty {});
    };
    if daemon.agents().begin_fetch(&name) {
        tokio::spawn(run_fetch(daemon, name, npm, lock));
    }
    Ok(Empty {})
}

fn npm_parts(loaded: &Loaded) -> Option<(NpmStart, Option<Vec<u8>>)> {
    match loaded {
        Loaded::Usable(definition) => match &definition.profile.start {
            Start::Npm(npm) => Some((npm.clone(), definition.lock.clone())),
            Start::Command(_) => None,
        },
        Loaded::Broken { .. } => None,
    }
}

async fn run_fetch(daemon: Arc<Daemon>, name: String, npm: NpmStart, lock: Option<Vec<u8>>) {
    announce(&daemon, &name).await;
    let env = daemon.agents().env().await;
    let worker = Arc::clone(&daemon);
    let fetched = tokio::task::spawn_blocking(move || {
        let installer = Arc::clone(&worker.config().installer);
        adapter::fetch(
            worker.agents().home(),
            &npm,
            lock.as_deref(),
            installer.as_ref(),
            &env,
        )
        .map_err(|error| fetch_problem(&npm, error, &worker.secret_values()))
    })
    .await;
    let problem = match fetched {
        Ok(Ok(())) => None,
        Ok(Err(problem)) => Some(problem),
        Err(error) => Some(NotReady {
            state: AgentState::NeedsFetch,
            reason: error.to_string(),
        }),
    };
    if let Some(problem) = &problem {
        tracing::warn!(
            agent = name,
            reason = problem.reason,
            "the adapter fetch failed"
        );
    }
    daemon.agents().end_fetch(&name, problem);
    announce(&daemon, &name).await;
}

fn fetch_problem(npm: &NpmStart, error: FetchError, known_values: &[String]) -> NotReady {
    let label = adapter::label(npm);
    match error {
        FetchError::Checksum => NotReady {
            state: AgentState::Broken,
            reason: format!(
                "The download of {label} doesn't match its checksum. tako didn't run it."
            ),
        },
        FetchError::Download(failed) | FetchError::Install(failed) => NotReady {
            state: AgentState::NeedsFetch,
            reason: format!("Couldn't fetch {label}. {}", failed.shown(known_values)),
        },
        FetchError::Disk(error) => NotReady {
            state: AgentState::NeedsFetch,
            reason: format!("Couldn't fetch {label}: {error}."),
        },
    }
}

pub async fn announce(daemon: &Arc<Daemon>, name: &str) {
    let Some(snapshot) = daemon.agents().snapshot(name) else {
        return;
    };
    let env = daemon.agents().env().await;
    let describer = Arc::clone(daemon);
    let described =
        tokio::task::spawn_blocking(move || describer.agents().describe(&snapshot, &env)).await;
    if let Ok(agent) = described {
        daemon.notify_apps(method::AGENT_CHANGED, agent);
    }
}
