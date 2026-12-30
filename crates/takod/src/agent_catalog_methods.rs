use std::collections::BTreeMap;
use std::sync::Arc;

use futures::StreamExt;
use futures::stream;
use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::agent::{Agent, AgentCopy, AgentState, AgentUsedByResult};
use tako_protocol::agent_catalog::{
    AgentCatalog, AgentCatalogChanged, CatalogAgent, CatalogGroup, CatalogState,
};
use tako_protocol::method;
use tako_protocol::types::Empty;

use crate::agents::acp_registry::{self, Get, ListedAgent, REGISTRY_URL};
use crate::agents::adapter;
use crate::agents::catalog::LastRead;
use crate::agents::env::AgentEnv;
use crate::agents::installed;
use crate::agents::installer::Job;
use crate::agents::load::{Definition, Loaded};
use crate::agents::profile::{About, Start};
use crate::agents::{Agents, Snapshot};
use crate::daemon::Daemon;
use crate::params::field;
use crate::{agent_methods, arm_methods, timestamp};

const SIZES_AT_ONCE: usize = 4;

pub async fn catalog(daemon: Arc<Daemon>) -> Result<AgentCatalog, RpcError> {
    let job = Job::with(daemon.agents().env().await);
    let reader = Arc::clone(&daemon);
    let is_read = in_the_background(move || read_the_registry(&reader, &job)).await?;
    let last = daemon.agents().catalog().last_read();
    let agents = every_agent(&daemon, &last).await?;
    if is_read {
        tokio::spawn(ask_for_sizes(Arc::clone(&daemon), last.clone()));
    }
    Ok(AgentCatalog {
        agents,
        read_at: last.read_at,
        is_offline: !is_read,
    })
}

async fn in_the_background<Answer: Send + 'static>(
    work: impl FnOnce() -> Answer + Send + 'static,
) -> Result<Answer, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

fn read_the_registry(daemon: &Daemon, job: &Job) -> bool {
    let text = match daemon.config().installer.read(REGISTRY_URL, job) {
        Ok(text) => text,
        Err(error) => {
            tracing::warn!(error = error.shown(&[]), "can't read the ACP registry");
            return false;
        }
    };
    match acp_registry::parse(&text) {
        Ok(agents) => {
            daemon
                .agents()
                .catalog()
                .keep(agents, timestamp::now_in_seconds());
            true
        }
        Err(error) => {
            tracing::warn!(%error, "the ACP registry has a format tako can't read");
            false
        }
    }
}

async fn ask_for_sizes(daemon: Arc<Daemon>, last: LastRead) {
    let unknown = last.agents.iter().filter_map(|agent| match &agent.get {
        Get::Archive { download, .. } if last.size_of(agent).is_none() => {
            Some((agent.name.clone(), download.clone()))
        }
        _ => None,
    });
    let unknown: Vec<_> = unknown.collect();
    if unknown.is_empty() {
        return;
    }
    let env = daemon.agents().env().await;
    let asked = stream::iter(unknown).map(|(name, download)| {
        let (asker, job) = (Arc::clone(&daemon), Job::with(env.clone()));
        async move {
            let answer = in_the_background(move || {
                let bytes = asker.config().installer.size(&download.url, &job)?;
                Some((download.sha256, bytes))
            });
            Some((name, answer.await.ok()??))
        }
    });
    let answered: Vec<_> = asked
        .buffer_unordered(SIZES_AT_ONCE)
        .filter_map(futures::future::ready)
        .collect()
        .await;
    let names: Vec<String> = answered.iter().map(|(name, _)| name.clone()).collect();
    let sizes: BTreeMap<String, u64> = answered.into_iter().map(|(_, size)| size).collect();
    daemon.agents().catalog().keep_sizes(sizes);
    announce_all(&daemon, &names).await;
}

pub async fn announce(daemon: &Arc<Daemon>, name: &str) {
    announce_all(daemon, &[name.to_string()]).await;
}

async fn announce_all(daemon: &Arc<Daemon>, names: &[String]) {
    let last = daemon.agents().catalog().last_read();
    let Ok(agents) = every_agent(daemon, &last).await else {
        return;
    };
    let changed: Vec<CatalogAgent> = agents
        .into_iter()
        .filter(|agent| names.contains(&agent.name))
        .collect();
    if !changed.is_empty() {
        let changed = AgentCatalogChanged { agents: changed };
        daemon.notify_apps(method::AGENT_CATALOG_CHANGED, changed);
    }
}

async fn every_agent(daemon: &Arc<Daemon>, last: &LastRead) -> Result<Vec<CatalogAgent>, RpcError> {
    let env = daemon.agents().env().await;
    let (describer, last) = (Arc::clone(daemon), last.clone());
    in_the_background(move || {
        let agents = describer.agents();
        let tested = tested_agents(agents, &env);
        let more = more_agents(agents, &last);
        [tested, more].into_iter().flat_map(yours_first).collect()
    })
    .await
}

fn yours_first(mut agents: Vec<CatalogAgent>) -> Vec<CatalogAgent> {
    agents.sort_by_key(|agent| {
        let is_here = matches!(agent.state, CatalogState::Yours | CatalogState::Installed);
        !is_here
    });
    agents
}

fn tested_agents(agents: &Agents, env: &AgentEnv) -> Vec<CatalogAgent> {
    let snapshots: Vec<Snapshot> = agents
        .shipped_names()
        .iter()
        .filter_map(|name| agents.snapshot(name))
        .collect();
    let described = agent_methods::describe_all(agents, &snapshots, env);
    let described = described.into_iter().zip(&snapshots);
    described
        .map(|(agent, snapshot)| tested(agents, agent, snapshot))
        .collect()
}

fn tested(agents: &Agents, agent: Agent, snapshot: &Snapshot) -> CatalogAgent {
    let definition = match &snapshot.loaded {
        Loaded::Usable(definition) => Some(definition.as_ref()),
        Loaded::Broken { .. } => None,
    };
    let offer = definition.map(offer_of).unwrap_or_default();
    let failed = agents.problem(&agent.name);
    let (state, reason) = match (agent.state, agent.copy, failed) {
        (AgentState::Fetching, ..) => (CatalogState::Installing, None),
        (AgentState::Broken, ..) => (CatalogState::Failed, agent.reason),
        (AgentState::Ready, Some(AgentCopy::Takos), _) => (CatalogState::Installed, None),
        (AgentState::Ready, ..) => (CatalogState::Yours, None),
        (_, _, Some(problem)) => (CatalogState::Failed, Some(problem.reason)),
        (AgentState::NeedsFetch, Some(AgentCopy::Yours), _) => (CatalogState::Yours, None),
        _ if !offer.is_there => (CatalogState::CantInstall, agent.reason),
        (AgentState::TooOld, ..) => (CatalogState::CanInstall, agent.reason),
        _ => (CatalogState::CanInstall, None),
    };
    let about = definition.and_then(|definition| definition.profile.about.as_ref());
    CatalogAgent {
        name: agent.name,
        shown_name: agent.shown_name,
        group: CatalogGroup::Tested,
        state,
        reason,
        version: agent.version.or(offer.version),
        maker: about.map(|about| about.maker.clone()),
        license: about.map(|about| about.license.clone()),
        page: about.map(|about| about.page.clone()),
        bytes: offer.bytes,
    }
}

#[derive(Default)]
struct Offer {
    is_there: bool,
    version: Option<String>,
    bytes: Option<u64>,
}

fn offer_of(definition: &Definition) -> Offer {
    match &definition.profile.start {
        Start::Npm(_) => Offer {
            is_there: true,
            version: None,
            bytes: definition.profile.start.copy_bytes(),
        },
        Start::Command(command) => {
            command
                .takos_copy
                .as_ref()
                .map_or_else(Offer::default, |copy| Offer {
                    is_there: true,
                    version: Some(copy.version.clone()),
                    bytes: definition.profile.start.copy_bytes(),
                })
        }
        Start::Installed(_) => Offer::default(),
    }
}

fn more_agents(agents: &Agents, last: &LastRead) -> Vec<CatalogAgent> {
    let shipped = agents.shipped_names();
    let tested: Vec<String> = shipped
        .iter()
        .filter_map(|name| agents.profile(name)?.about)
        .flat_map(|about: About| about.registry)
        .chain(shipped.iter().cloned())
        .collect();
    let mut listed = last.agents.clone();
    listed.extend(
        installed::read_all(agents.home())
            .into_iter()
            .filter(|installed| last.find(&installed.name).is_none()),
    );
    listed
        .into_iter()
        .filter(|agent| !tested.contains(&agent.name))
        .map(|agent| more(agents, last, agent))
        .collect()
}

fn more(agents: &Agents, last: &LastRead, listed: ListedAgent) -> CatalogAgent {
    let snapshot = agents.snapshot(&listed.name);
    let installed = snapshot.and_then(|snapshot| match snapshot.loaded {
        Loaded::Usable(definition) => Some(definition.profile.start),
        Loaded::Broken { .. } => None,
    });
    let bytes = last.size_of(&listed);
    let (state, reason) = if agents.is_fetching(&listed.name) {
        (CatalogState::Installing, None)
    } else if let Some(problem) = agents.problem(&listed.name) {
        (CatalogState::Failed, Some(problem.reason))
    } else {
        match (&installed, &listed.get) {
            (Some(Start::Installed(_)), _) => (CatalogState::Installed, None),
            (Some(_), _) => (CatalogState::Yours, None),
            (None, Get::Nothing { why }) => (CatalogState::CantInstall, Some(why.clone())),
            (None, _) => (CatalogState::CanInstall, None),
        }
    };
    let version = match installed {
        Some(Start::Installed(installed)) => Some(installed.version),
        Some(_) => None,
        None => Some(listed.version),
    };
    CatalogAgent {
        name: listed.name,
        shown_name: listed.shown_name,
        group: CatalogGroup::More,
        state,
        reason,
        version,
        maker: listed.maker,
        license: listed.license,
        page: listed.page,
        bytes,
    }
}

pub async fn used_by(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<AgentUsedByResult, RpcError> {
    let name: String = field(params.as_ref(), "agent")?;
    let arms = arms_on_takos_copy(&daemon, &name).await;
    Ok(AgentUsedByResult { arms: arms.len() })
}

async fn arms_on_takos_copy(daemon: &Arc<Daemon>, name: &str) -> Vec<tako_protocol::arm::ArmId> {
    let described = agent_methods::describe(daemon, name).await;
    if described.is_some_and(|agent| agent.copy == Some(AgentCopy::Takos)) {
        daemon.arms().of_agent(name)
    } else {
        Vec::new()
    }
}

pub async fn remove(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let name: String = field(params.as_ref(), "agent")?;
    let snapshot = daemon
        .agents()
        .snapshot(&name)
        .ok_or_else(|| RpcError::not_found("agent", &name))?;
    let Loaded::Usable(definition) = snapshot.loaded else {
        return Err(RpcError::not_found("agent", &name));
    };
    daemon.agents().stop_fetch(&name);
    let _ = daemon.agents().until_fetched(&name).await;
    let arms = arms_on_takos_copy(&daemon, &name).await;
    arm_methods::stop_arms(&daemon, &arms).await;
    let start = definition.profile.start;
    let is_listed = matches!(start, Start::Installed(_));
    let (remover, agent) = (Arc::clone(&daemon), name.clone());
    in_the_background(move || {
        let home = remover.agents().home();
        match &start {
            Start::Npm(npm) => adapter::remove_copies_with_agent(home, npm),
            Start::Command(_) | Start::Installed(_) => installed::remove(home, &agent),
        }
    })
    .await?
    .map_err(|error| RpcError::internal(format!("Can't delete it: {error}.")))?;
    daemon.agents().reload();
    daemon.agents().forget_problem(&name);
    agent_methods::announce(&daemon, &name).await;
    announce(&daemon, &name).await;
    if is_listed {
        daemon.notify_apps(method::AGENT_LIST_CHANGED, Empty {});
    }
    Ok(Empty {})
}
