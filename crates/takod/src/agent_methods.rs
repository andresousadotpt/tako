use std::io;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::agent::{Agent, AgentFetching, AgentListResult, AgentState};
use tako_protocol::method;
use tako_protocol::types::Empty;
use tokio::task::JoinHandle;

use crate::agents::adapter::{self, Contents, Fetch, FetchError};
use crate::agents::env::AgentEnv;
use crate::agents::installer::{NO_SPACE_LEFT, NOT_WHAT_ITS_MAKER_PUBLISHED};
use crate::agents::load::Loaded;
use crate::agents::own_agent;
use crate::agents::profile::{NpmStart, Start};
use crate::agents::start::NotReady;
use crate::agents::{Agents, Snapshot};
use crate::daemon::Daemon;
use crate::params::field;
use crate::trust_methods;

const WAITS_FOR_THE_FIRST_READ: Duration = Duration::from_secs(3);
const WAITS_IN_A_CALL: Duration = Duration::from_secs(5);
const BETWEEN_PROGRESS: Duration = Duration::from_millis(500);
const BYTES_IN_A_MEGABYTE: u64 = 1_000_000;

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
    match npm_parts(&snapshot.loaded) {
        Some((npm, lock)) => begin_fetch(&daemon, name, npm, lock),
        None => announce(&daemon, &name).await,
    }
    Ok(Empty {})
}

pub async fn until_fetched(daemon: &Arc<Daemon>, name: &str) -> Result<(), NotReady> {
    let snapshot = daemon.agents().snapshot(name);
    let parts = snapshot.and_then(|snapshot| npm_parts(&snapshot.loaded));
    if let Some((npm, lock)) = parts {
        begin_fetch(daemon, name.to_string(), npm, lock);
    }
    daemon.agents().until_fetched(name).await
}

fn begin_fetch(daemon: &Arc<Daemon>, name: String, npm: NpmStart, lock: Option<Vec<u8>>) {
    if daemon.agents().begin_fetch(&name) {
        tokio::spawn(run_fetch(Arc::clone(daemon), name, npm, lock));
    }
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
    let agent = name.clone();
    let fetched = tokio::task::spawn_blocking(move || {
        let home = worker.agents().home();
        let what = Fetch {
            npm: &npm,
            lock: lock.as_deref(),
            contents: own_agent::choose(home, &npm, &env).to_fetch(),
        };
        let installer = Arc::clone(&worker.config().installer);
        let _progress = Progress::start(&worker, &agent, &what);
        adapter::fetch(home, &what, installer.as_ref(), &env)
            .map_err(|error| fetch_problem(&npm, error, &worker.secret_values()))
    })
    .await;
    let problem = match fetched {
        Ok(Ok(())) => None,
        Ok(Err(problem)) => Some(problem),
        Err(error) => Some(NotReady::new(AgentState::NeedsFetch, error.to_string())),
    };
    if let Some(problem) = &problem {
        tracing::warn!(
            agent = name,
            reason = problem.reason,
            details = problem.details,
            "the adapter fetch failed"
        );
    }
    daemon.agents().end_fetch(&name, problem);
    announce(&daemon, &name).await;
}

struct Progress {
    ticks: JoinHandle<()>,
}

impl Progress {
    fn start(daemon: &Arc<Daemon>, agent: &str, what: &Fetch) -> Progress {
        let (daemon, agent) = (Arc::clone(daemon), agent.to_string());
        let (npm, contents) = (what.npm.clone(), what.contents);
        let total_bytes = npm.megabytes.map(|sizes| {
            BYTES_IN_A_MEGABYTE
                * match contents {
                    Contents::AdapterAlone => sizes.alone,
                    Contents::WithAgent => sizes.with_agent,
                }
        });
        let ticks = tokio::spawn(async move {
            loop {
                tokio::time::sleep(BETWEEN_PROGRESS).await;
                let (counting, its_npm) = (Arc::clone(&daemon), npm.clone());
                let counted = tokio::task::spawn_blocking(move || {
                    adapter::fetched_bytes(counting.agents().home(), &its_npm, contents)
                });
                let Ok(bytes) = counted.await else {
                    return;
                };
                let fetching = AgentFetching {
                    agent: agent.clone(),
                    bytes: total_bytes.map_or(bytes, |total| bytes.min(total)),
                    total_bytes,
                };
                daemon.notify_apps(method::AGENT_FETCHING, fetching);
            }
        });
        Progress { ticks }
    }
}

impl Drop for Progress {
    fn drop(&mut self) {
        self.ticks.abort();
    }
}

fn fetch_problem(npm: &NpmStart, error: FetchError, known_values: &[String]) -> NotReady {
    let label = adapter::label(npm);
    let not_ready = |reason: String| NotReady::new(AgentState::NeedsFetch, reason);
    match error {
        FetchError::Checksum => not_ready(NOT_WHAT_ITS_MAKER_PUBLISHED.to_string()).with_details(
            format!("The download of {label} doesn't match its checksum."),
        ),
        FetchError::Download(failed) | FetchError::Install(failed) => {
            let details = format!("Couldn't fetch {label}. {}", failed.shown(known_values));
            not_ready(failed.reason()).with_details(details)
        }
        FetchError::Disk(error) => {
            let reason = match error.kind() {
                io::ErrorKind::StorageFull => NO_SPACE_LEFT.to_string(),
                _ => format!("Couldn't write {label} to the disk."),
            };
            not_ready(reason).with_details(format!("Couldn't fetch {label}: {error}."))
        }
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
