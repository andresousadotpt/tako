use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostType {
    Github,
    Gitlab,
    Other,
}

impl HostType {
    pub fn cli(self) -> Option<&'static str> {
        match self {
            HostType::Github => Some("gh"),
            HostType::Gitlab => Some("glab"),
            HostType::Other => None,
        }
    }
}
