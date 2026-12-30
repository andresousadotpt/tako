use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::agent::{AgentFetching, AgentState};
use tako_protocol::arm::AgentNotReadyData;
use tako_protocol::method;
use tako_protocol::types::Empty;
use tokio::task::JoinHandle;

use crate::agents::Agents;
use crate::agents::acp_registry::{Get, ListedAgent};
use crate::agents::adapter::{self, Contents, Fetch, FetchError};
use crate::agents::download;
use crate::agents::env::AgentEnv;
use crate::agents::installed;
use crate::agents::installer::{Installer, Job, NO_SPACE_LEFT, NOT_WHAT_ITS_MAKER_PUBLISHED};
use crate::agents::load::Loaded;
use crate::agents::node::{self, Node};
use crate::agents::own_agent;
use crate::agents::profile::{BYTES_IN_A_MEGABYTE, NpmStart, Start, TakosCopy};
use crate::agents::run::StopSwitch;
use crate::agents::start::NotReady;
use crate::daemon::Daemon;
use crate::params::field;
use crate::{agent_catalog_methods, agent_methods};

const BETWEEN_PROGRESS: Duration = Duration::from_millis(500);
const NPM: &str = "npm";

#[derive(Debug, Clone)]
enum Wanted {
    Adapter {
        npm: NpmStart,
        lock: Option<Vec<u8>>,
    },
    Copy {
        name: String,
        copy: TakosCopy,
    },
    Listed(ListedAgent),
}

struct Failed {
    label: String,
    source: String,
    bytes: Option<u64>,
    error: FetchError,
}

#[derive(Debug, Clone)]
struct Part {
    target: PathBuf,
    bytes: Option<u64>,
}

pub async fn fetch(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let name: String = field(params.as_ref(), "agent")?;
    match wanted(daemon.agents(), &name) {
        Some(Wanted::Listed(ListedAgent {
            get: Get::Nothing { why },
            ..
        })) => Err(RpcError::agent_not_ready(AgentNotReadyData {
            agent: name,
            state: AgentState::NotInstalled,
            reason: why,
        })),
        Some(wanted) => {
            begin(&daemon, name, wanted);
            Ok(Empty {})
        }
        None if daemon.agents().snapshot(&name).is_some() => {
            agent_methods::announce(&daemon, &name).await;
            Ok(Empty {})
        }
        None => Err(RpcError::not_found("agent", &name)),
    }
}

pub fn stop_fetch(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let name: String = field(params, "agent")?;
    daemon.agents().stop_fetch(&name);
    Ok(Empty {})
}

pub async fn until_fetched(daemon: &Arc<Daemon>, name: &str) -> Result<(), NotReady> {
    if let Some(wanted) = wanted(daemon.agents(), name) {
        begin(daemon, name.to_string(), wanted);
    }
    daemon.agents().until_fetched(name).await
}

fn begin(daemon: &Arc<Daemon>, name: String, wanted: Wanted) {
    if let Some(switch) = daemon.agents().begin_fetch(&name) {
        tokio::spawn(run(Arc::clone(daemon), name, wanted, switch));
    }
}

fn wanted(agents: &Agents, name: &str) -> Option<Wanted> {
    let listed = || agents.catalog().last_read().find(name).cloned();
    let Some(snapshot) = agents.snapshot(name) else {
        return listed().map(Wanted::Listed);
    };
    let Loaded::Usable(definition) = snapshot.loaded else {
        return None;
    };
    match definition.profile.start {
        Start::Npm(npm) => Some(Wanted::Adapter {
            npm,
            lock: definition.lock,
        }),
        Start::Command(command) => command.takos_copy.map(|copy| Wanted::Copy {
            name: name.to_string(),
            copy,
        }),
        Start::Installed(installed) => {
            let update = listed()
                .filter(|listed| listed.get.is_something() && listed.is_newer_than(&installed));
            Some(Wanted::Listed(update.unwrap_or(installed)))
        }
    }
}

async fn run(daemon: Arc<Daemon>, name: String, wanted: Wanted, switch: StopSwitch) {
    announce(&daemon, &name).await;
    let job = Job {
        env: daemon.agents().env().await,
        switch: switch.clone(),
    };
    let (worker, agent, what) = (Arc::clone(&daemon), name.clone(), wanted.clone());
    let fetched = tokio::task::spawn_blocking(move || {
        let home = worker.agents().home();
        let _progress = Progress::start(&worker, &agent, parts(home, &what, &job.env));
        get(home, &what, worker.config().installer.as_ref(), job)
            .map_err(|failed| problem(failed, &worker.secret_values()))
    })
    .await;
    let problem = match fetched {
        Ok(Ok(())) => None,
        Ok(Err(_)) if switch.is_stopped() => None,
        Ok(Err(problem)) => Some(problem),
        Err(error) => Some(NotReady::new(AgentState::NeedsFetch, error.to_string())),
    };
    if let Some(problem) = &problem {
        tracing::warn!(
            agent = name,
            reason = problem.reason,
            details = problem.details,
            "the agent fetch failed"
        );
    } else {
        remove_old_copies(&daemon, &name, &wanted);
    }
    daemon.agents().reload();
    daemon.agents().end_fetch(&name, problem);
    announce(&daemon, &name).await;
    if matches!(wanted, Wanted::Listed(_)) {
        daemon.notify_apps(method::AGENT_LIST_CHANGED, Empty {});
    }
}

async fn announce(daemon: &Arc<Daemon>, name: &str) {
    agent_methods::announce(daemon, name).await;
    agent_catalog_methods::announce(daemon, name).await;
}

fn remove_old_copies(daemon: &Daemon, name: &str, wanted: &Wanted) {
    let version = match wanted {
        Wanted::Copy { copy, .. } => &copy.version,
        Wanted::Listed(agent) => &agent.version,
        Wanted::Adapter { .. } => return,
    };
    if daemon.arms().of_agent(name).is_empty() {
        installed::remove_old_copies(daemon.agents().home(), name, version);
    }
}

impl Wanted {
    fn needs_node(&self) -> bool {
        match self {
            Wanted::Adapter { .. } => true,
            Wanted::Copy { copy, .. } => copy.runs_with_node,
            Wanted::Listed(agent) => matches!(agent.get, Get::Npm { .. }),
        }
    }
}

fn get(
    home: &Path,
    wanted: &Wanted,
    installer: &dyn Installer,
    mut job: Job,
) -> Result<(), Failed> {
    if wanted.needs_node() {
        if node::to_install(home, &job.env) == Node::Missing {
            let node = node::pinned();
            download::get(&node::folder(home), &node, installer, &job).map_err(|error| Failed {
                label: format!("Node {}", node::PINNED),
                source: download::host_of(&node.url),
                bytes: Some(node::PINNED_BYTES),
                error,
            })?;
        }
        job.env = node::env_for_npm(home, &job.env);
    }
    let bytes = bytes_of(home, wanted, &job.env);
    let (label, source, got) = match wanted {
        Wanted::Adapter { npm, lock } => {
            let what = Fetch {
                npm,
                lock: lock.as_deref(),
                contents: own_agent::choose(home, npm, &job.env).to_fetch(),
            };
            let got = adapter::fetch(home, &what, installer, &job);
            (adapter::label(npm), NPM.to_string(), got)
        }
        Wanted::Copy { name, copy } => (
            format!("{name} {}", copy.version),
            download::host_of(&copy.download.url),
            download::get(&copy.folder(home, name), &copy.download, installer, &job),
        ),
        Wanted::Listed(agent) => {
            let source = match &agent.get {
                Get::Archive { download, .. } => download::host_of(&download.url),
                Get::Npm { .. } | Get::Nothing { .. } => NPM.to_string(),
            };
            let label = format!("{} {}", agent.shown_name, agent.version);
            (label, source, installed::get(home, agent, installer, &job))
        }
    };
    got.map_err(|error| Failed {
        label,
        source,
        bytes,
        error,
    })
}

fn bytes_of(home: &Path, wanted: &Wanted, env: &AgentEnv) -> Option<u64> {
    let megabytes = match wanted {
        Wanted::Adapter { npm, .. } => {
            let sizes = npm.megabytes?;
            match own_agent::choose(home, npm, env).to_fetch() {
                Contents::AdapterAlone => sizes.alone,
                Contents::WithAgent => sizes.with_agent,
            }
        }
        Wanted::Copy { copy, .. } => copy.megabytes,
        Wanted::Listed(_) => return None,
    };
    Some(megabytes * BYTES_IN_A_MEGABYTE)
}

fn parts(home: &Path, wanted: &Wanted, env: &AgentEnv) -> Vec<Part> {
    let node =
        (wanted.needs_node() && node::to_install(home, env) == Node::Missing).then(|| Part {
            target: node::folder(home),
            bytes: Some(node::PINNED_BYTES),
        });
    let target = match wanted {
        Wanted::Adapter { npm, .. } => {
            let contents = own_agent::choose(home, npm, env).to_fetch();
            adapter::install_folder(home, npm, contents)
        }
        Wanted::Copy { name, copy } => copy.folder(home, name),
        Wanted::Listed(agent) => installed::folder_of(home, agent),
    };
    let itself = Part {
        target,
        bytes: bytes_of(home, wanted, env),
    };
    node.into_iter().chain([itself]).collect()
}

impl Part {
    fn fetched(&self) -> u64 {
        if installed::is_complete(&self.target) {
            return self.bytes.unwrap_or_default();
        }
        let partial = adapter::partial_folder(&self.target);
        let archive = partial.join(download::ARCHIVE_FILE).metadata();
        let bytes = archive.map_or_else(|_| adapter::bytes_in(&partial), |file| file.len());
        self.bytes.map_or(bytes, |total| bytes.min(total))
    }
}

struct Progress {
    ticks: JoinHandle<()>,
}

impl Progress {
    fn start(daemon: &Arc<Daemon>, agent: &str, parts: Vec<Part>) -> Progress {
        let (daemon, agent) = (Arc::clone(daemon), agent.to_string());
        let parts = Arc::new(with_known_sizes(&daemon, &agent, parts));
        let total_bytes = parts.iter().map(|part| part.bytes).sum();
        let ticks = tokio::spawn(async move {
            loop {
                tokio::time::sleep(BETWEEN_PROGRESS).await;
                let counted = Arc::clone(&parts);
                let counting = tokio::task::spawn_blocking(move || {
                    counted.iter().map(Part::fetched).sum::<u64>()
                });
                let Ok(bytes) = counting.await else {
                    return;
                };
                let fetching = AgentFetching {
                    agent: agent.clone(),
                    bytes,
                    total_bytes,
                };
                daemon.notify_apps(method::AGENT_FETCHING, fetching);
            }
        });
        Progress { ticks }
    }
}

fn with_known_sizes(daemon: &Daemon, agent: &str, mut parts: Vec<Part>) -> Vec<Part> {
    if let Some(itself) = parts.last_mut()
        && itself.bytes.is_none()
    {
        let last = daemon.agents().catalog().last_read();
        itself.bytes = last.find(agent).and_then(|listed| last.size_of(listed));
    }
    parts
}

impl Drop for Progress {
    fn drop(&mut self) {
        self.ticks.abort();
    }
}

fn problem(failed: Failed, known_values: &[String]) -> NotReady {
    let Failed {
        label,
        source,
        bytes,
        error,
    } = failed;
    let not_ready = |reason: String| NotReady::new(AgentState::NeedsFetch, reason);
    match error {
        FetchError::Checksum => not_ready(NOT_WHAT_ITS_MAKER_PUBLISHED.to_string()).with_details(
            format!("The download of {label} doesn't match its checksum."),
        ),
        FetchError::NoChecksum(why) => {
            not_ready("tako can't check every part of it, so it didn't install it.".to_string())
                .with_details(why)
        }
        FetchError::Unpack(why) => {
            let why = tako_redact::redact(&why, known_values);
            not_ready("tako can't open the download.".to_string())
                .with_details(format!("Couldn't install {label}. {why}"))
        }
        FetchError::Download(error) | FetchError::Install(error) => {
            let details = format!("Couldn't fetch {label}. {}", error.shown(known_values));
            not_ready(with_what_it_needs(error.reason(&source), bytes)).with_details(details)
        }
        FetchError::Disk(error) => {
            let reason = match error.kind() {
                io::ErrorKind::StorageFull => with_what_it_needs(NO_SPACE_LEFT.to_string(), bytes),
                _ => format!("Couldn't write {label} to the disk."),
            };
            not_ready(reason).with_details(format!("Couldn't fetch {label}: {error}."))
        }
    }
}

fn with_what_it_needs(reason: String, bytes: Option<u64>) -> String {
    match bytes {
        Some(bytes) if reason == NO_SPACE_LEFT => {
            format!("{reason} It needs {} MB.", bytes / BYTES_IN_A_MEGABYTE)
        }
        _ => reason,
    }
}
