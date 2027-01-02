use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::repo_or_folder::RepoOrFolder;
use crate::types::{Empty, SessionId};
use crate::{code, method};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleScope {
    Shipped,
    Global,
    Repo,
    Bot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleList {
    Allow,
    Ask,
    Deny,
    Drop,
}

impl RuleList {
    pub const ALL: [RuleList; 4] = [
        RuleList::Allow,
        RuleList::Ask,
        RuleList::Deny,
        RuleList::Drop,
    ];

    pub fn key(self) -> &'static str {
        match self {
            RuleList::Allow => "allow",
            RuleList::Ask => "ask",
            RuleList::Deny => "deny",
            RuleList::Drop => "drop",
        }
    }
}

const RULE_TYPES: [&str; 5] = ["run", "edit", "read", "fetch", "mcp"];

pub fn looks_like_a_rule(text: &str) -> bool {
    let Some((name, rest)) = text.trim().split_once('(') else {
        return false;
    };
    let body = rest.strip_suffix(')');
    RULE_TYPES.contains(&name.trim()) && body.is_some_and(|body| !body.trim().is_empty())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRule {
    pub scope: RuleScope,
    pub list: RuleList,
    pub rule: String,
    pub file: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleError {
    pub scope: RuleScope,
    pub list: Option<RuleList>,
    pub rule: String,
    pub file: Option<PathBuf>,
    pub line: Option<u32>,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRuleListParams {
    #[serde(default)]
    pub session: Option<SessionId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRuleListResult {
    pub rules: Vec<PermissionRule>,
    pub errors: Vec<RuleError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRuleChangeParams {
    pub scope: RuleScope,
    #[serde(default)]
    pub folder: Option<PathBuf>,
    pub list: RuleList,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadRuleData {
    pub rule: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotTrustedData {
    pub folder: PathBuf,
    pub arm: Option<ArmId>,
}

impl RpcError {
    pub fn bad_rule(rule: &str, message: &str) -> RpcError {
        RpcError::new(
            code::BAD_RULE,
            format!("The rule {rule} doesn't parse: {message}"),
        )
        .with_data(BadRuleData {
            rule: rule.to_string(),
            message: message.to_string(),
        })
    }

    pub fn not_trusted(folder: &Path, own: RepoOrFolder) -> RpcError {
        RpcError::new(
            code::NOT_TRUSTED,
            format!(
                "You haven't trusted the {} at {}.",
                own.word(),
                folder.display()
            ),
        )
        .with_data(NotTrustedData {
            folder: folder.to_path_buf(),
            arm: None,
        })
    }

    pub fn worktree_not_trusted(folder: &Path, arm: &ArmId) -> RpcError {
        RpcError::new(
            code::NOT_TRUSTED,
            format!("The config in {arm}'s worktree isn't what you trusted."),
        )
        .with_data(NotTrustedData {
            folder: folder.to_path_buf(),
            arm: Some(arm.clone()),
        })
    }
}

impl Client {
    pub fn list_permission_rules(
        &self,
        session: Option<&SessionId>,
    ) -> Result<PermissionRuleListResult, CallError> {
        let params = PermissionRuleListParams {
            session: session.cloned(),
        };
        self.call_with(method::PERMISSION_RULE_LIST, &params)
    }

    pub fn add_permission_rule(
        &self,
        change: &PermissionRuleChangeParams,
    ) -> Result<Empty, CallError> {
        self.call_with(method::PERMISSION_RULE_ADD, change)
    }

    pub fn remove_permission_rule(
        &self,
        change: &PermissionRuleChangeParams,
    ) -> Result<Empty, CallError> {
        self.call_with(method::PERMISSION_RULE_REMOVE, change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_has_a_type_and_something_in_its_brackets() {
        for rule in [
            "run(npm test *)",
            " edit(src/**) ",
            "mcp(linear/list_issues)",
        ] {
            assert!(looks_like_a_rule(rule), "{rule}");
        }
        for text in [
            "",
            "run npm test",
            "run()",
            "run( )",
            "push(main)",
            "run(npm test",
        ] {
            assert!(!looks_like_a_rule(text), "{text}");
        }
    }
}
