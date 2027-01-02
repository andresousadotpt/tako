use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::arm::ArmId;
use crate::bot::BotId;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::storage::FileError;
use crate::types::{Empty, SessionId};
use crate::{code, method};

pub const SECRET_NAME_CHARS: usize = 64;
pub const RELAY_ARGS: [&str; 2] = ["mcp", "relay"];
pub const RELAY_HTTP_FLAG: &str = "--http";
pub const RELAY_HEADERS_VARIABLE: &str = "TAKO_MCP_HEADERS";
pub const RELAY_SERVER_VARIABLE: &str = "TAKO_MCP_SERVER";
pub const RELAY_AGENT_VARIABLE: &str = "TAKO_MCP_AGENT";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpScope {
    Global,
    Repo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTransport {
    Stdio,
    Http,
    Sse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryState {
    Sent,
    Relayed,
    LeftOut,
    Unchecked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentDelivery {
    pub agent: String,
    pub state: DeliveryState,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretState {
    pub name: String,
    pub set: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SignInId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInAnswer {
    Accept,
    Decline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInState {
    Asked,
    Opened,
    SignedIn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerSignIn {
    pub sign_in: SignInId,
    pub agent: String,
    pub host: String,
    pub state: SignInState,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerRow {
    pub name: String,
    pub scope: McpScope,
    pub file: PathBuf,
    pub transport: Option<McpTransport>,
    pub agents: Vec<AgentDelivery>,
    pub secrets: Vec<SecretState>,
    pub sign_in: Vec<ServerSignIn>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundServer {
    pub agent: String,
    pub file: PathBuf,
    pub name: String,
    pub transport: Option<McpTransport>,
    pub clash: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerList {
    pub servers: Vec<McpServerRow>,
    pub found: Vec<FoundServer>,
    pub broken: Vec<FileError>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerListParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<BotId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpServerAddParams {
    pub scope: McpScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    pub name: String,
    pub server: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerRemoveParams {
    pub scope: McpScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerCopyParams {
    pub agent: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerAddToAgentParams {
    pub name: String,
    pub agent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerReportSignInParams {
    pub server: String,
    pub agent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerSignInParams {
    pub sign_in: SignInId,
    pub answer: SignInAnswer,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerSignInResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerReconnectParams {
    pub agent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInAsked {
    pub sign_in: SignInId,
    pub arm: Option<ArmId>,
    pub agent: String,
    pub server: Option<String>,
    pub host: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedIn {
    pub sign_in: SignInId,
    pub agent: String,
    pub server: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CantSignInData {
    pub agent: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameTakenData {
    pub name: String,
    pub file: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CantAddData {
    pub agent: String,
    pub reason: String,
}

pub fn secret_name(server: &str, field: &str) -> String {
    let name = format!("{}-{}", name_part(server), name_part(field));
    name.chars().take(SECRET_NAME_CHARS).collect()
}

fn name_part(text: &str) -> String {
    text.chars()
        .map(|character| character.to_ascii_lowercase())
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '-'
            }
        })
        .collect()
}

impl RpcError {
    pub fn name_taken(name: &str, file: &Path) -> RpcError {
        RpcError::new(
            code::NAME_TAKEN,
            format!("{} already has a server named {name}.", file.display()),
        )
        .with_data(NameTakenData {
            name: name.to_string(),
            file: file.to_path_buf(),
        })
    }

    pub fn cant_add(agent: &str, reason: &str) -> RpcError {
        RpcError::new(code::CANT_ADD, reason.to_string()).with_data(CantAddData {
            agent: agent.to_string(),
            reason: reason.to_string(),
        })
    }

    pub fn cant_sign_in(agent: &str, reason: &str) -> RpcError {
        RpcError::new(code::CANT_SIGN_IN, reason.to_string()).with_data(CantSignInData {
            agent: agent.to_string(),
            reason: reason.to_string(),
        })
    }

    pub fn mcp_file_broken(error: FileError) -> RpcError {
        let message = format!("Fix {} first.", error.path.display());
        RpcError::new(code::MCP_FILE_BROKEN, message).with_data(error)
    }
}

impl Client {
    pub fn list_mcp_servers(
        &self,
        session: Option<&SessionId>,
    ) -> Result<McpServerList, CallError> {
        let params = McpServerListParams {
            session: session.cloned(),
            bot: None,
        };
        self.call_with(method::MCP_SERVER_LIST, &params)
    }

    pub fn mcp_servers_of_bot(&self, bot: &BotId) -> Result<McpServerList, CallError> {
        let params = McpServerListParams {
            session: None,
            bot: Some(bot.clone()),
        };
        self.call_with(method::MCP_SERVER_LIST, &params)
    }

    pub fn add_mcp_server(&self, params: &McpServerAddParams) -> Result<Empty, CallError> {
        self.call_with(method::MCP_SERVER_ADD, params)
    }

    pub fn remove_mcp_server(&self, params: &McpServerRemoveParams) -> Result<Empty, CallError> {
        self.call_with(method::MCP_SERVER_REMOVE, params)
    }

    pub fn copy_mcp_server(&self, agent: &str, name: &str) -> Result<Empty, CallError> {
        let params = McpServerCopyParams {
            agent: agent.to_string(),
            name: name.to_string(),
        };
        self.call_with(method::MCP_SERVER_COPY, &params)
    }

    pub fn add_mcp_server_to_agent(&self, name: &str, agent: &str) -> Result<Empty, CallError> {
        let params = McpServerAddToAgentParams {
            name: name.to_string(),
            agent: agent.to_string(),
        };
        self.call_with(method::MCP_SERVER_ADD_TO_AGENT, &params)
    }

    pub fn report_mcp_sign_in(&self, server: &str, agent: &str) -> Result<Empty, CallError> {
        let params = McpServerReportSignInParams {
            server: server.to_string(),
            agent: agent.to_string(),
        };
        self.call_with(method::MCP_SERVER_REPORT_SIGN_IN, &params)
    }

    pub fn answer_mcp_sign_in(
        &self,
        sign_in: &SignInId,
        answer: SignInAnswer,
    ) -> Result<McpServerSignInResult, CallError> {
        let params = McpServerSignInParams {
            sign_in: sign_in.clone(),
            answer,
        };
        self.call_with(method::MCP_SERVER_SIGN_IN, &params)
    }

    pub fn reconnect_mcp_servers(&self, agent: &str) -> Result<Empty, CallError> {
        let params = McpServerReconnectParams {
            agent: agent.to_string(),
        };
        self.call_with(method::MCP_SERVER_RECONNECT, &params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_on_linear_is_linear_token() {
        assert_eq!(secret_name("linear", "token"), "linear-token");
    }

    #[test]
    fn an_env_name_is_lowercased() {
        assert_eq!(
            secret_name("sentry", "SENTRY_AUTH_TOKEN"),
            "sentry-sentry_auth_token"
        );
    }

    #[test]
    fn odd_characters_become_dashes() {
        assert_eq!(secret_name("My Server", "x/y"), "my-server-x-y");
    }

    #[test]
    fn a_long_name_is_cut_to_64() {
        let name = secret_name(&"a".repeat(80), "token");
        assert_eq!(name.len(), SECRET_NAME_CHARS);
    }
}
