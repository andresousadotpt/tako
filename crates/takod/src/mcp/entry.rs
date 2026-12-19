use std::net::SocketAddr;

use agent_client_protocol::v1::schema::{
    AgentCapabilities, ContentBlock, HttpHeader, McpServer, McpServerHttp, SystemPrompt,
};
use tako_protocol::arm::ArmId;

use super::token::Grant;
use super::{SERVER_NAME, context, server};
use crate::daemon::Daemon;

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
}

pub fn tako_setup(
    daemon: &Daemon,
    caller: &SetupFor<'_>,
    capabilities: &AgentCapabilities,
) -> TakoSetup {
    let Some(address) = daemon.mcp().address() else {
        return TakoSetup::default();
    };
    if !capabilities.mcp_capabilities.http {
        return TakoSetup::default();
    }
    let text = caller
        .saved_context
        .map_or_else(|| context_text(daemon), str::to_string);
    let grant = Grant {
        arm: caller.arm.clone(),
        agent: caller.agent.to_string(),
        context: text.clone(),
        search_tool_meta: daemon.agents().search_tool_meta(caller.agent),
    };
    match daemon.mcp().tokens().issue(grant) {
        Ok(token) => TakoSetup {
            mcp_servers: vec![http_entry(address, &token)],
            system_prompt: takes_system_prompt(capabilities).then(|| append(text.clone())),
            context: Some(text),
        },
        Err(error) => {
            tracing::warn!(%error, "can't make an MCP token");
            TakoSetup::default()
        }
    }
}

fn context_text(daemon: &Daemon) -> String {
    context::build(&context::source_names(&daemon.settings().values))
}

pub fn http_entry(address: SocketAddr, token: &str) -> McpServer {
    let header = HttpHeader::new(TOKEN_HEADER, format!("Bearer {token}"));
    McpServer::Http(McpServerHttp::new(SERVER_NAME, server::url(address)).headers(vec![header]))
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
    use std::path::PathBuf;

    use agent_client_protocol::v1::schema::{
        McpCapabilities, SessionCapabilities, SessionSystemPromptCapabilities, SystemPromptMode,
    };
    use serde_json::json;

    use super::*;
    use crate::config::Config;

    const ADDRESS: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 49_152));

    fn daemon() -> Daemon {
        let daemon = Daemon::new(Config::new(PathBuf::from("/unused")));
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
            saved_context: saved,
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
    fn an_agent_without_http_gets_nothing_until_the_mcp_relay() {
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
