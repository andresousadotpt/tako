use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::types::Empty;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSource {
    Shipped,
    Yours,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Ready,
    NotInstalled,
    NeedsFetch,
    NeedsNode,
    Fetching,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    ReadOnly,
    Ask,
    AcceptEdits,
    AutoReview,
    FullAccess,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    pub name: String,
    pub source: AgentSource,
    pub state: AgentState,
    pub reason: Option<String>,
    pub version: Option<String>,
    pub modes: Vec<PermissionMode>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentListResult {
    pub agents: Vec<Agent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentFetchParams {
    pub agent: String,
}

impl Client {
    pub fn list_agents(&self) -> Result<AgentListResult, CallError> {
        self.call(method::AGENT_LIST, None)
    }

    pub fn fetch_agent(&self, agent: &str) -> Result<Empty, CallError> {
        let params = AgentFetchParams {
            agent: agent.to_string(),
        };
        let params = serde_json::to_value(params).map_err(CallError::Json)?;
        self.call(method::AGENT_FETCH, Some(params))
    }
}
