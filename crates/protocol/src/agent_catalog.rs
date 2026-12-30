use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::client::{CallError, Client};
use crate::method;

const CATALOG_LIMIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogGroup {
    Tested,
    More,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogState {
    Yours,
    Installed,
    CanInstall,
    CantInstall,
    Installing,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogAgent {
    pub name: String,
    pub shown_name: String,
    pub group: CatalogGroup,
    pub state: CatalogState,
    pub reason: Option<String>,
    pub version: Option<String>,
    pub maker: Option<String>,
    pub license: Option<String>,
    pub page: Option<String>,
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCatalog {
    pub agents: Vec<CatalogAgent>,
    pub read_at: Option<String>,
    pub is_offline: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCatalogChanged {
    pub agents: Vec<CatalogAgent>,
}

impl Client {
    pub fn agent_catalog(&self) -> Result<AgentCatalog, CallError> {
        self.call_within(CATALOG_LIMIT, method::AGENT_CATALOG, None)
    }
}
