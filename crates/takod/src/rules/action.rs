use std::path::PathBuf;

use super::rule::RuleType;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Run(String),
    Edit(PathBuf),
    Read(PathBuf),
    Fetch(String),
    Mcp { server: String, tool: String },
    ModeChange,
    Unknown,
}

impl Action {
    pub fn rule_type(&self) -> Option<RuleType> {
        match self {
            Action::Run(_) => Some(RuleType::Run),
            Action::Edit(_) => Some(RuleType::Edit),
            Action::Read(_) => Some(RuleType::Read),
            Action::Fetch(_) => Some(RuleType::Fetch),
            Action::Mcp { .. } => Some(RuleType::Mcp),
            Action::ModeChange | Action::Unknown => None,
        }
    }
}
