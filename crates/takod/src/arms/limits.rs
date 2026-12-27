use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm_file::ArmTool;

use crate::agents::profile::Deny;
use crate::definitions::arm::Arm;
use crate::rules::rule::RuleType;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub arm_file: String,
    pub tools: BTreeSet<ArmTool>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub permissions: Value,
}

impl Limits {
    pub fn of(arm: &Arm) -> Limits {
        Limits {
            arm_file: arm.name.clone(),
            tools: arm.tools.clone(),
            permissions: arm.permissions.clone(),
        }
    }

    pub fn denied(&self) -> BTreeSet<RuleType> {
        RuleType::ALL
            .into_iter()
            .filter(|rule_type| !self.tools.contains(&tool_of(*rule_type)))
            .collect()
    }

    pub fn may_change_files(&self) -> bool {
        self.tools.contains(&ArmTool::Edit) || self.tools.contains(&ArmTool::Run)
    }

    pub fn takes_your_servers(&self) -> bool {
        self.tools.contains(&ArmTool::Mcp)
    }

    pub fn fit_mode(&self, mode: PermissionMode, deny: Option<&Deny>) -> PermissionMode {
        let agent_can_hide_its_edit_tools = deny.is_some_and(|deny| !deny.tools.edit.is_empty());
        if self.tools.contains(&ArmTool::Edit) || agent_can_hide_its_edit_tools {
            mode
        } else {
            PermissionMode::ReadOnly
        }
    }
}

fn tool_of(rule_type: RuleType) -> ArmTool {
    match rule_type {
        RuleType::Run => ArmTool::Run,
        RuleType::Edit => ArmTool::Edit,
        RuleType::Read => ArmTool::Read,
        RuleType::Fetch => ArmTool::Fetch,
        RuleType::Mcp => ArmTool::Mcp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::profile::Profile;
    use crate::agents::shipped::SHIPPED;
    use crate::definitions::shipped_arms;

    fn profile(name: &str) -> Profile {
        SHIPPED
            .iter()
            .map(|shipped| {
                let path = std::path::Path::new(shipped.profile.name);
                crate::agents::profile::parse(path, shipped.profile.text).unwrap()
            })
            .find(|profile| profile.name == name)
            .unwrap()
    }

    fn limits(arm: &str) -> Limits {
        let arms = shipped_arms();
        Limits::of(arms.iter().find(|listed| listed.name == arm).unwrap())
    }

    #[test]
    fn denies_every_tool_that_the_list_leaves_out() {
        assert_eq!(
            limits("skeptic").denied(),
            BTreeSet::from([RuleType::Edit, RuleType::Fetch, RuleType::Mcp])
        );
        assert!(limits("writer").denied().is_empty());
    }

    #[test]
    fn an_arm_that_cant_edit_only_reads_on_an_agent_that_cant_hide_tools() {
        let mode = |arm, agent| {
            limits(arm).fit_mode(PermissionMode::FullAccess, profile(agent).deny.as_ref())
        };
        assert_eq!(mode("reviewer", "codex"), PermissionMode::ReadOnly);
        assert_eq!(mode("writer", "codex"), PermissionMode::FullAccess);
        assert_eq!(mode("reviewer", "claude-code"), PermissionMode::FullAccess);
    }
}
