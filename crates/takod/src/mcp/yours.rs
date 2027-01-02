use std::path::{Path, PathBuf};
use std::sync::Arc;

use agent_client_protocol::v1::schema::{AgentCapabilities, McpCapabilities};
use tako_platform::secrets::SecretStore;
use tako_protocol::mcp_server::{
    FoundServer, McpServerList, McpServerRow, SecretState, ServerSignIn,
};
use tako_protocol::method;
use tako_protocol::types::SessionId;

use super::deliver::{self, Target};
use super::entry::TakoSetup;
use super::found;
use super::list::{self, Server, Source};
use crate::agents::env::AgentEnv;
use crate::agents::load::Loaded;
use crate::agents::profile::Profile;
use crate::daemon::Daemon;

struct AgentView {
    profile: Profile,
    capabilities: Option<McpCapabilities>,
    needs_sign_in: Vec<String>,
}

struct ListView {
    sources: Vec<Source>,
    agents: Vec<AgentView>,
    env: AgentEnv,
    home: PathBuf,
    user_home: Option<PathBuf>,
    store: Arc<dyn SecretStore>,
    tako_cli: PathBuf,
    sign_ins: Vec<(String, ServerSignIn)>,
}

pub async fn add_yours(
    daemon: &Daemon,
    session: Option<&SessionId>,
    agent: &str,
    capabilities: &AgentCapabilities,
    mut tako: TakoSetup,
) -> TakoSetup {
    let capabilities = capabilities.mcp_capabilities.clone();
    let mcp = daemon.mcp();
    let seen_new = mcp.capabilities().remember(agent, &capabilities);
    let cleared = mcp.sign_in_needed().clear_agent(agent);
    let signed_in_cleared = mcp.sign_ins().clear_agent(agent);
    if seen_new || cleared || signed_in_cleared {
        notify_changed(daemon).await;
    }
    let sources = sources(daemon, session);
    let env = daemon.agents().env().await;
    let home = daemon.config().home.clone();
    let store = Arc::clone(&daemon.config().secrets);
    let tako_cli = daemon.config().tako_cli.clone();
    let shown_name = daemon.agents().shown_name(agent);
    let agent = agent.to_string();
    let sent = tokio::task::spawn_blocking(move || {
        let target = Target {
            agent: &agent,
            shown_name: &shown_name,
            capabilities: &capabilities,
            env: &env,
            home: &home,
            store: store.as_ref(),
            tako_cli: &tako_cli,
            needs_sign_in: &[],
        };
        deliver::send(&list::read_all(&sources), &target)
    })
    .await
    .unwrap_or_else(|error| {
        tracing::warn!(%error, "can't build your MCP server list");
        Vec::new()
    });
    tako.mcp_servers.extend(sent);
    tako
}

pub fn sources(daemon: &Daemon, session: Option<&SessionId>) -> Vec<Source> {
    let folders = session
        .and_then(|session| daemon.session_folders(session).ok())
        .unwrap_or_default();
    sources_in(daemon, &folders)
}

pub fn sources_in(daemon: &Daemon, folders: &[PathBuf]) -> Vec<Source> {
    std::iter::once(Source::global(&daemon.config().home))
        .chain(folders.iter().map(|folder| {
            let trust = daemon.trust();
            Source::repo(
                folder,
                trust.repo_or_folder(folder),
                trust.is_trusted(folder),
            )
        }))
        .collect()
}

pub fn usable_profiles(daemon: &Daemon) -> Vec<Profile> {
    daemon
        .agents()
        .snapshots()
        .into_iter()
        .filter_map(|snapshot| match snapshot.loaded {
            Loaded::Usable(definition) => Some(definition.profile),
            Loaded::Broken { .. } => None,
        })
        .collect()
}

pub async fn server_list(daemon: &Daemon, session: Option<&SessionId>) -> McpServerList {
    let agents = usable_profiles(daemon)
        .into_iter()
        .map(|profile| AgentView {
            capabilities: daemon.mcp().capabilities().of(&profile.name),
            needs_sign_in: daemon.mcp().sign_in_needed().servers_of(&profile.name),
            profile,
        })
        .collect();
    let view = ListView {
        sources: sources(daemon, session),
        agents,
        env: daemon.agents().env().await,
        home: daemon.config().home.clone(),
        user_home: daemon.config().agent_env.user_home.clone(),
        store: Arc::clone(&daemon.config().secrets),
        tako_cli: daemon.config().tako_cli.clone(),
        sign_ins: daemon.mcp().sign_ins().rows(),
    };
    tokio::task::spawn_blocking(move || build_list(&view))
        .await
        .unwrap_or_default()
}

pub async fn notify_changed(daemon: &Daemon) {
    let list = server_list(daemon, None).await;
    daemon.notify_apps(method::MCP_SERVER_CHANGED, list);
}

fn build_list(view: &ListView) -> McpServerList {
    let list = list::read_all(&view.sources);
    let servers: Vec<McpServerRow> = list
        .servers
        .iter()
        .map(|server| row(server, view))
        .collect();
    let found = found_servers(view, &servers);
    McpServerList {
        servers,
        found,
        broken: list.broken,
    }
}

fn row(server: &Server, view: &ListView) -> McpServerRow {
    let entry = server.entry.as_ref();
    McpServerRow {
        name: server.name.clone(),
        scope: server.scope,
        file: server.file.clone(),
        transport: entry.ok().map(list::Entry::transport),
        agents: entry
            .map(|entry| {
                view.agents
                    .iter()
                    .map(|agent| delivery(server, entry, agent, view))
                    .collect()
            })
            .unwrap_or_default(),
        secrets: entry
            .map(|entry| secret_states(&entry.secret_names(), view.store.as_ref()))
            .unwrap_or_default(),
        sign_in: sign_ins_of(&server.name, &view.sign_ins),
        error: entry.err().cloned(),
    }
}

fn delivery(
    server: &Server,
    entry: &list::Entry,
    agent: &AgentView,
    view: &ListView,
) -> tako_protocol::mcp_server::AgentDelivery {
    let Some(capabilities) = &agent.capabilities else {
        return deliver::unchecked(&agent.profile.name, &agent.profile.shown_name);
    };
    let target = Target {
        agent: &agent.profile.name,
        shown_name: &agent.profile.shown_name,
        capabilities,
        env: &view.env,
        home: &view.home,
        store: view.store.as_ref(),
        tako_cli: &view.tako_cli,
        needs_sign_in: &agent.needs_sign_in,
    };
    deliver::preview(server, entry, &target)
}

fn sign_ins_of(name: &str, sign_ins: &[(String, ServerSignIn)]) -> Vec<ServerSignIn> {
    sign_ins
        .iter()
        .filter(|(server, _)| server == name)
        .map(|(_, row)| row.clone())
        .collect()
}

fn secret_states(names: &[String], store: &dyn SecretStore) -> Vec<SecretState> {
    names
        .iter()
        .map(|name| SecretState {
            name: name.clone(),
            set: store.contains(name).unwrap_or(false),
        })
        .collect()
}

fn found_servers(view: &ListView, yours: &[McpServerRow]) -> Vec<FoundServer> {
    view.agents
        .iter()
        .flat_map(|agent| {
            found::read(
                &agent.profile.name,
                &agent.profile.mcp_config,
                view.user_home.as_deref(),
            )
        })
        .map(|entry| FoundServer {
            transport: entry.transport(),
            clash: yours.iter().any(|row| row.name == entry.name),
            agent: entry.agent,
            file: entry.file,
            name: entry.name,
        })
        .collect()
}

pub fn global_file(home: &Path) -> PathBuf {
    Source::global(home).file
}
