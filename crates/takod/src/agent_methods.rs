use std::sync::Arc;
use std::thread;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::agent::{Agent, AgentListResult, AgentState};
use tako_protocol::method;
use tako_protocol::types::Empty;

use crate::agents::adapter::{self, FetchError};
use crate::agents::env::AgentEnv;
use crate::agents::load::Loaded;
use crate::agents::profile::{NpmStart, Start};
use crate::agents::start::NotReady;
use crate::agents::{Agents, Snapshot};
use crate::daemon::Daemon;
use crate::params::field;
use crate::trust_methods;

pub fn start(daemon: &Arc<Daemon>) {
    daemon.agents().reload();
    let daemon = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || {
        let env = AgentEnv::read(&daemon.config().agent_env);
        daemon.agents().set_env(env);
    });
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
