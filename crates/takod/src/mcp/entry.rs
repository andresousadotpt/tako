use std::net::SocketAddr;
use std::path::Path;

use agent_client_protocol::v1::schema::{
    AgentCapabilities, ContentBlock, HttpHeader, McpServer, McpServerHttp, SystemPrompt,
};
use tako_protocol::arm::ArmId;
use tako_protocol::mcp_server::McpTransport;

use super::bot_tools;
use super::context::{self, PullRequestContext};
use super::relay::{self, Relayed};
use super::token::Grant;
use super::{SERVER_NAME, server};
use crate::bots::record::Part;
use crate::daemon::Daemon;

const ONLY_THE_LIBRARY: &str = "tako holds the user's knowledge library. Call tako's search tool before you answer from memory.";
const ONLY_NOTES: &str =
    "tako holds the user's notes. Call tako's search tool before you answer from memory.";
pub const TOKEN_HEADER: &str = "Authorization";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TakoSetup {
    pub mcp_servers: Vec<McpServer>,
    pub system_prompt: Option<SystemPrompt>,
    pub context: Option<String>,
}

pub struct SetupFor<'a> {
    pub arm: &'a ArmId,
    pub agent: &'a str,
    pub saved_context: Option<&'a str>,
    pub knowledge: Option<&'a str>,
    pub rules: Option<&'a str>,
    pub pull_request: Option<PullRequestContext>,
}

impl SetupFor<'_> {
    fn under(&self, context: &str) -> String {
        let parts = [Some(context), self.knowledge, self.rules];
        let parts: Vec<&str> = parts.into_iter().flatten().collect();
        parts.join("\n\n")
    }
}

pub fn tako_setup(
    daemon: &Daemon,
    caller: &SetupFor<'_>,
    capabilities: &AgentCapabilities,
) -> TakoSetup {
    let Some(address) = daemon.mcp().address() else {
        return TakoSetup::default();
    };
    let Some(reach) = reach(daemon, capabilities) else {
        return TakoSetup::default();
    };
    let text = caller
        .saved_context
        .map_or_else(|| new_context(daemon, caller), str::to_string);
    let grant = Grant {
        arm: caller.arm.clone(),
        agent: caller.agent.to_string(),
        context: text.clone(),
        search_tools_meta: daemon.agents().search_tools_meta(caller.agent),
    };
    match daemon.mcp().tokens().issue(grant) {
        Ok(token) => TakoSetup {
            mcp_servers: vec![reach.entry(address, &token)],
            system_prompt: takes_system_prompt(capabilities).then(|| append(caller.under(&text))),
            context: Some(text),
        },
        Err(error) => {
            tracing::warn!(%error, "can't make an MCP token");
            TakoSetup::default()
        }
    }
}

enum Reach<'a> {
    Http,
    Relay(&'a Path),
}

impl Reach<'_> {
    fn entry(&self, address: SocketAddr, token: &str) -> McpServer {
        match self {
            Reach::Http => http_entry(address, token),
            Reach::Relay(program) => relay_entry(program, address, token),
        }
    }
}

fn reach<'a>(daemon: &'a Daemon, capabilities: &AgentCapabilities) -> Option<Reach<'a>> {
    if capabilities.mcp_capabilities.http {
        return Some(Reach::Http);
    }
    relay::program(&daemon.config().tako_cli)
        .inspect_err(|reason| tracing::warn!(reason, "can't give tako's MCP server to an agent"))
        .ok()
        .map(Reach::Relay)
}

fn new_context(daemon: &Daemon, caller: &SetupFor<'_>) -> String {
    let text = context_text(daemon, caller.arm);
    match &caller.pull_request {
        Some(theirs) => format!("{text}\n{}", theirs.line()),
        None => text,
    }
}

fn context_text(daemon: &Daemon, arm: &ArmId) -> String {
    let key_line = daemon.config().key_line;
    let linked = || context::source_names(&daemon.settings().values);
    let Some(bot) = bot_tools::caller(daemon, arm) else {
        return context::build(key_line, &linked());
    };
    let own_line = match bot.part {
        Part::TheBot => bot_tools::KEY_LINE,
        Part::InItsLoop => bot_tools::KEY_LINE_IN_ITS_LOOP,
    };
    let reach = bot_tools::Reach::of_a_bot(&bot.setup);
    let knowledge = match (reach.library, reach.notes) {
        (true, true) => context::build(key_line, &linked()),
        (true, false) => context::build(ONLY_THE_LIBRARY, &linked()),
        (false, true) => ONLY_NOTES.to_string(),
        (false, false) => return own_line.to_string(),
    };
    format!("{own_line}\n{knowledge}")
}

pub fn http_entry(address: SocketAddr, token: &str) -> McpServer {
    let header = HttpHeader::new(TOKEN_HEADER, format!("Bearer {token}"));
    McpServer::Http(McpServerHttp::new(SERVER_NAME, server::url(address)).headers(vec![header]))
}

pub fn relay_entry(program: &Path, address: SocketAddr, token: &str) -> McpServer {
    let relayed = Relayed {
        name: SERVER_NAME,
        transport: McpTransport::Http,
        url: server::url(address),
        headers: vec![(TOKEN_HEADER.to_string(), format!("Bearer {token}"))],
    };
    relay::entry(program, relayed, None)
}

fn takes_system_prompt(capabilities: &AgentCapabilities) -> bool {
    capabilities.session_capabilities.system_prompt.is_some()
}

fn append(text: String) -> SystemPrompt {
    SystemPrompt::new(vec![ContentBlock::from(text)])
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddrV4};
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use agent_client_protocol::v1::schema::{
        McpCapabilities, SessionCapabilities, SessionSystemPromptCapabilities, SystemPromptMode,
    };
    use serde_json::json;

    use super::*;
    use crate::config::Config;

    const ADDRESS: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 49_152));

    fn daemon() -> Daemon {
        daemon_with_cli(PathBuf::from("/unused/tako"))
    }

    fn daemon_with_cli(tako_cli: PathBuf) -> Daemon {
        let mut config = Config::new(PathBuf::from("/unused"));
        config.tako_cli = tako_cli;
        let daemon = Daemon::new(config);
        daemon.mcp().listening_at(ADDRESS);
        daemon
    }

    fn capabilities(http: bool, system_prompt: bool) -> AgentCapabilities {
        let mut sessions = SessionCapabilities::new();
        if system_prompt {
            sessions = sessions.system_prompt(SessionSystemPromptCapabilities::new());
        }
        AgentCapabilities::new()
            .mcp_capabilities(McpCapabilities::new().http(http))
            .session_capabilities(sessions)
    }

    fn arm() -> ArmId {
        ArmId("fake-1".to_string())
    }

    fn setup_for(
        daemon: &Daemon,
        saved: Option<&str>,
        capabilities: &AgentCapabilities,
    ) -> TakoSetup {
        let arm = arm();
        let caller = SetupFor {
            arm: &arm,
            agent: "fake",
            pull_request: None,
            saved_context: saved,
            knowledge: None,
            rules: None,
        };
        tako_setup(daemon, &caller, capabilities)
    }

    #[test]
    fn an_agent_with_http_gets_takos_server_with_a_live_token() {
        let daemon = daemon();
        let setup = setup_for(&daemon, None, &capabilities(true, false));
        let entry = serde_json::to_value(&setup.mcp_servers).unwrap();
        assert_eq!(entry[0]["type"], "http");
        assert_eq!(entry[0]["name"], "tako");
        assert_eq!(entry[0]["url"], "http://127.0.0.1:49152/mcp");
        assert_eq!(entry[0]["headers"][0]["name"], "Authorization");
        let bearer = entry[0]["headers"][0]["value"].as_str().unwrap();
        let token = bearer.strip_prefix("Bearer ").unwrap();
        assert_eq!(daemon.mcp().tokens().find(token).unwrap().arm, arm());
        assert!(setup.system_prompt.is_none());
    }

    #[test]
    fn an_agent_that_takes_a_system_prompt_gets_the_context_text_appended() {
        let setup = setup_for(&daemon(), None, &capabilities(true, true));
        let prompt = setup.system_prompt.unwrap();
        assert_eq!(prompt.mode, SystemPromptMode::Append);
        let content = serde_json::to_value(&prompt.content).unwrap();
        assert_eq!(
            content,
            json!([{ "type": "text", "text": context::KEY_LINE }])
        );
    }

    #[test]
    fn rules_come_after_the_context_and_only_in_the_system_prompt() {
        let arm = arm();
        let caller = SetupFor {
            arm: &arm,
            agent: "fake",
            pull_request: None,
            saved_context: Some("The context."),
            knowledge: None,
            rules: Some("The rules."),
        };

        let setup = tako_setup(&daemon(), &caller, &capabilities(true, true));

        let content = serde_json::to_value(&setup.system_prompt.unwrap().content).unwrap();
        assert_eq!(content[0]["text"], "The context.\n\nThe rules.");
        assert_eq!(setup.context.as_deref(), Some("The context."));
    }

    #[test]
    fn an_agent_without_http_gets_takos_server_through_the_mcp_relay() {
        let folder = tempfile::tempdir().unwrap();
        let tako_cli = folder.path().join("tako");
        std::fs::write(&tako_cli, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&tako_cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        let daemon = daemon_with_cli(tako_cli.clone());
        let setup = setup_for(&daemon, None, &capabilities(false, true));
        let entry = serde_json::to_value(&setup.mcp_servers).unwrap();
        assert_eq!(entry[0]["name"], "tako");
        assert_eq!(entry[0]["command"], json!(tako_cli));
        assert_eq!(
            entry[0]["args"],
            json!(["mcp", "relay", "--http", "http://127.0.0.1:49152/mcp"])
        );
        assert_eq!(entry[0]["env"][0]["name"], "TAKO_MCP_HEADERS");
        let headers: serde_json::Value =
            serde_json::from_str(entry[0]["env"][0]["value"].as_str().unwrap()).unwrap();
        let token = headers["Authorization"]
            .as_str()
            .unwrap()
            .strip_prefix("Bearer ")
            .unwrap();
        assert_eq!(daemon.mcp().tokens().find(token).unwrap().arm, arm());
        assert!(setup.system_prompt.is_some());
    }

    #[test]
    fn an_agent_without_http_gets_nothing_without_the_relay_program() {
        let setup = setup_for(&daemon(), None, &capabilities(false, true));
        assert!(setup.mcp_servers.is_empty());
        assert!(setup.system_prompt.is_none());
        assert!(setup.context.is_none());
    }

    #[test]
    fn a_restored_arm_gets_its_saved_text_again() {
        let daemon = daemon();
        let setup = setup_for(&daemon, Some("The saved text."), &capabilities(true, true));
        assert_eq!(setup.context.as_deref(), Some("The saved text."));
        let content = serde_json::to_value(&setup.system_prompt.unwrap().content).unwrap();
        assert_eq!(content[0]["text"], "The saved text.");
        let bearer = serde_json::to_value(&setup.mcp_servers).unwrap()[0]["headers"][0]["value"]
            .as_str()
            .unwrap()
            .to_string();
        let token = bearer.strip_prefix("Bearer ").unwrap();
        assert_eq!(
            daemon.mcp().tokens().find(token).unwrap().context,
            "The saved text."
        );
    }

    #[test]
    fn no_listener_means_no_tako_entry() {
        let daemon = Daemon::new(Config::new(PathBuf::from("/unused")));
        let setup = setup_for(&daemon, None, &capabilities(true, true));
        assert!(setup.mcp_servers.is_empty());
    }
}
