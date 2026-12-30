use std::collections::BTreeMap;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::arm_file::ArmTool;
use crate::client::{CallError, Client};
use crate::method;
use crate::model::{GrayedOutModel, ModelEfforts};
use crate::types::Empty;

const REMOVE_LIMIT: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSource {
    Shipped,
    Yours,
    Installed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentCopy {
    Yours,
    Takos,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Ready,
    NotInstalled,
    TooOld,
    NeedsFetch,
    Fetching,
    Broken,
}

impl AgentState {
    pub fn can_start_an_arm(self) -> bool {
        matches!(
            self,
            AgentState::Ready | AgentState::NeedsFetch | AgentState::Fetching
        )
    }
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
    #[serde(default)]
    pub model_names: BTreeMap<String, String>,
    pub grayed_out_models: Vec<GrayedOutModel>,
    pub efforts: Vec<ModelEfforts>,
    pub attach: Option<AgentCli>,
    #[serde(default)]
    pub hides_tools: Vec<ArmTool>,
    #[serde(default)]
    pub has_sandbox: bool,
    #[serde(default)]
    pub details: Option<String>,
    #[serde(default)]
    pub copy: Option<AgentCopy>,
    #[serde(default)]
    pub update: Option<String>,
    #[serde(default)]
    pub is_signed_out: bool,
    #[serde(default)]
    pub can_sign_in: bool,
    pub copy_bytes: Option<u64>,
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

pub fn model_name<'a>(agents: &'a [Agent], agent: &str, model: &'a str) -> &'a str {
    agents
        .iter()
        .find(|listed| listed.name == agent)
        .and_then(|listed| listed.model_names.get(model))
        .map_or(model, String::as_str)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentListResult {
    pub agents: Vec<Agent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentFetching {
    pub agent: String,
    pub bytes: u64,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentParams {
    pub agent: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentUsedByResult {
    pub arms: usize,
}

impl Client {
    pub fn list_agents(&self) -> Result<AgentListResult, CallError> {
        self.call(method::AGENT_LIST, None)
    }

    pub fn fetch_agent(&self, agent: &str) -> Result<Empty, CallError> {
        self.call_about_agent(method::AGENT_FETCH, agent)
    }

    pub fn stop_fetch(&self, agent: &str) -> Result<Empty, CallError> {
        self.call_about_agent(method::AGENT_STOP_FETCH, agent)
    }

    pub fn remove_agent(&self, agent: &str) -> Result<Empty, CallError> {
        let params = AgentParams {
            agent: agent.to_string(),
        };
        self.call_with_within(REMOVE_LIMIT, method::AGENT_REMOVE, &params)
    }

    pub fn arms_on_agent(&self, agent: &str) -> Result<AgentUsedByResult, CallError> {
        self.call_about_agent(method::AGENT_USED_BY, agent)
    }

    fn call_about_agent<Answer: DeserializeOwned>(
        &self,
        method: &str,
        agent: &str,
    ) -> Result<Answer, CallError> {
        let params = AgentParams {
            agent: agent.to_string(),
        };
        let params = serde_json::to_value(params).map_err(CallError::Json)?;
        self.call(method, Some(params))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude() -> Agent {
        Agent {
            name: "claude-code".to_string(),
            shown_name: "Claude Code".to_string(),
            source: AgentSource::Shipped,
            state: AgentState::Ready,
            reason: None,
            version: None,
            modes: Vec::new(),
            models: Vec::new(),
            model_names: BTreeMap::from([("sonnet".to_string(), "Sonnet 5.5".to_string())]),
            grayed_out_models: Vec::new(),
            efforts: Vec::new(),
            attach: None,
            hides_tools: Vec::new(),
            has_sandbox: false,
            details: None,
            copy: None,
            update: None,
            is_signed_out: false,
            can_sign_in: false,
            copy_bytes: None,
        }
    }

    #[test]
    fn an_agent_shows_its_shown_name_and_an_unknown_one_its_id() {
        let agents = [claude()];
        assert_eq!(shown_name(&agents, "claude-code"), "Claude Code");
        assert_eq!(shown_name(&agents, "mine"), "mine");
    }

    #[test]
    fn a_model_shows_the_name_its_agent_reported_or_its_id() {
        let agents = [claude()];
        assert_eq!(model_name(&agents, "claude-code", "sonnet"), "Sonnet 5.5");
        assert_eq!(model_name(&agents, "claude-code", "haiku"), "haiku");
        assert_eq!(model_name(&agents, "codex", "sonnet"), "sonnet");
    }
}
