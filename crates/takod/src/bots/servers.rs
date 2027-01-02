use std::path::Path;

use agent_client_protocol::v1::schema::{
    AgentCapabilities, CreateElicitationResponse, ElicitationAction, McpServer,
};
use tako_protocol::types::SessionId;

use super::confine;
use super::fallback::BotSandbox;
use super::found::Found;
use super::run::place;
use crate::acp::client::SignInRequest;
use crate::arms::runner::{ArmSpec, BotSpec};
use crate::daemon::Daemon;
use crate::mcp::entry::TakoSetup;
use crate::mcp::list::Source;
use crate::mcp::sign_in::server_in;
use crate::mcp::{list, yours};
use crate::session_methods::in_background;

pub async fn first_missing(daemon: &Daemon, run: &SessionId, wanted: &[String]) -> Option<String> {
    let sources = yours::sources(daemon, Some(run));
    let wanted = wanted.to_vec();
    let looked = in_background(move || first_missing_in(&sources, &wanted)).await;
    looked.ok().flatten()
}

pub fn first_missing_in(sources: &[Source], wanted: &[String]) -> Option<String> {
    if wanted.is_empty() {
        return None;
    }
    let listed = list::read_all(sources).servers;
    let is_listed = |name: &&String| listed.iter().any(|server| server.name == **name);
    wanted.iter().find(|name| !is_listed(name)).cloned()
}

pub fn sources_of(daemon: &Daemon, found: &Found) -> Vec<Source> {
    let works_in = found
        .read
        .as_ref()
        .ok()
        .and_then(|bot| place::folder_of(daemon, found, bot));
    yours::sources_in(daemon, &Vec::from_iter(works_in))
}

pub fn needs(server: &str) -> String {
    format!("Needs the MCP server {server}.")
}

fn cant_start(server: &str) -> String {
    format!("The MCP server {server} can't start. Look at it in Settings › MCP servers.")
}

pub async fn only_its_own(
    daemon: &Daemon,
    spec: &ArmSpec,
    bot: &BotSpec,
    worktree: &Path,
    capabilities: &AgentCapabilities,
    tako: TakoSetup,
) -> Result<TakoSetup, String> {
    let takos = tako.mcp_servers.len();
    if takos == 0 {
        return Err(format!(
            "tako can't give its tools to {}, so this bot can't end its run.",
            spec.shown_name
        ));
    }
    let session = Some(&spec.session);
    let mut with_yours = yours::add_yours(daemon, session, &spec.agent, capabilities, tako).await;
    let mut servers: Vec<McpServer> = with_yours.mcp_servers.drain(..takos).collect();
    for wanted in &bot.setup.mcp {
        let mut yours = with_yours.mcp_servers.iter();
        let found = yours.find(|server| name_of(server) == Some(wanted.as_str()));
        servers.push(found.cloned().ok_or_else(|| cant_start(wanted))?);
    }
    if let BotSandbox::AgentOnly(_) = bot.sandbox {
        servers = confine::wrap_servers(daemon, spec, worktree, servers)?;
    }
    Ok(TakoSetup {
        mcp_servers: servers,
        ..with_yours
    })
}

fn name_of(server: &McpServer) -> Option<&str> {
    match server {
        McpServer::Stdio(server) => Some(&server.name),
        McpServer::Http(server) => Some(&server.name),
        McpServer::Sse(server) => Some(&server.name),
        _ => None,
    }
}

pub fn decline_sign_in(daemon: &Daemon, run: &SessionId, servers: &[String], asked: SignInRequest) {
    let SignInRequest { request, responder } = asked;
    let problem = match server_in(&request.message, servers) {
        Some(server) => format!("Sign in to {server} in a session first."),
        None => "An MCP server wants you to sign in. Do it in a session first.".to_string(),
    };
    daemon.change_bot_run(run, |record| record.add_problem(problem));
    let _ = responder.respond(CreateElicitationResponse::new(ElicitationAction::Decline));
}
