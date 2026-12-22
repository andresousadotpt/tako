use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::model::{GrayedOutModel, ModelEfforts};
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

impl PermissionMode {
    pub const ALL: [PermissionMode; 5] = [
        PermissionMode::ReadOnly,
        PermissionMode::Ask,
        PermissionMode::AcceptEdits,
        PermissionMode::AutoReview,
        PermissionMode::FullAccess,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PermissionMode::ReadOnly => "Read only",
            PermissionMode::Ask => "Ask",
            PermissionMode::AcceptEdits => "Accept edits",
            PermissionMode::AutoReview => "Auto review",
            PermissionMode::FullAccess => "Full access",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    pub name: String,
    pub shown_name: String,
    pub source: AgentSource,
    pub state: AgentState,
    pub reason: Option<String>,
    pub version: Option<String>,
    pub modes: Vec<PermissionMode>,
    pub models: Vec<String>,
    pub grayed_out_models: Vec<GrayedOutModel>,
    pub efforts: Vec<ModelEfforts>,
    pub attach: Option<AgentCli>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCli {
    pub command: String,
    pub on_path: bool,
    pub note: Option<String>,
}

pub fn shown_name<'a>(agents: &'a [Agent], name: &'a str) -> &'a str {
    agents
        .iter()
        .find(|agent| agent.name == name)
        .map_or(name, |agent| &agent.shown_name)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_shows_its_shown_name_and_an_unknown_one_its_id() {
        let claude = Agent {
            name: "claude-code".to_string(),
            shown_name: "Claude Code".to_string(),
            source: AgentSource::Shipped,
            state: AgentState::Ready,
            reason: None,
            version: None,
            modes: Vec::new(),
            models: Vec::new(),
            grayed_out_models: Vec::new(),
            efforts: Vec::new(),
            attach: None,
        };
        let agents = [claude];
        assert_eq!(shown_name(&agents, "claude-code"), "Claude Code");
        assert_eq!(shown_name(&agents, "mine"), "mine");
    }
}
