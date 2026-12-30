use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;
use crate::storage::{FileError, RepoId};
use crate::types::{Empty, SessionId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptRulesParams {
    pub repo: RepoId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptRules {
    pub file: PathBuf,
    pub rules: Vec<String>,
    pub error: Option<FileError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleInAPromptParams {
    pub session: SessionId,
    pub prompt: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleInAPromptResult {
    pub found: Option<RuleToKeep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleToKeep {
    pub repo: RepoId,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepRuleParams {
    pub session: SessionId,
    pub repo: RepoId,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepRuleResult {
    pub rule: String,
    pub file: PathBuf,
}

impl Client {
    pub fn kept_rules(&self, repo: &RepoId) -> Result<KeptRules, CallError> {
        let repo = repo.clone();
        self.call_with(method::BUSINESS_KNOWLEDGE_LIST, &KeptRulesParams { repo })
    }

    pub fn rule_in_a_prompt(
        &self,
        params: &RuleInAPromptParams,
    ) -> Result<RuleInAPromptResult, CallError> {
        self.call_with(method::BUSINESS_KNOWLEDGE_FIND, params)
    }

    pub fn keep_rule(&self, params: &KeepRuleParams) -> Result<KeepRuleResult, CallError> {
        self.call_with(method::BUSINESS_KNOWLEDGE_KEEP, params)
    }

    pub fn take_back_rule(&self, params: &KeepRuleParams) -> Result<Empty, CallError> {
        self.call_with(method::BUSINESS_KNOWLEDGE_TAKE_BACK, params)
    }
}
