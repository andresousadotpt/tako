use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use super::acp_registry::{Get, ListedAgent};
use crate::atomic;

pub const CATALOG_FILE: &str = "acp-registry.json";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastRead {
    pub read_at: Option<String>,
    pub agents: Vec<ListedAgent>,
    #[serde(default)]
    pub sizes: BTreeMap<String, u64>,
}

impl LastRead {
    pub fn size_of(&self, agent: &ListedAgent) -> Option<u64> {
        match &agent.get {
            Get::Archive { download, .. } => self.sizes.get(&download.sha256).copied(),
            Get::Npm { .. } | Get::Nothing { .. } => None,
        }
    }

    pub fn find(&self, name: &str) -> Option<&ListedAgent> {
        self.agents.iter().find(|agent| agent.name == name)
    }
}

#[derive(Debug)]
pub struct Catalog {
    file: PathBuf,
    last: Mutex<Option<LastRead>>,
}

impl Catalog {
    pub fn new(cache: &Path) -> Catalog {
        Catalog {
            file: cache.join(CATALOG_FILE),
            last: Mutex::new(None),
        }
    }

    pub fn last_read(&self) -> LastRead {
        self.last().get_or_insert_with(|| read(&self.file)).clone()
    }

    pub fn keep(&self, agents: Vec<ListedAgent>, read_at: String) {
        self.change(|last| {
            last.sizes
                .retain(|sha256, _| agents.iter().any(|agent| is_checked_by(agent, sha256)));
            last.agents = agents;
            last.read_at = Some(read_at);
        });
    }

    pub fn keep_sizes(&self, sizes: BTreeMap<String, u64>) {
        self.change(|last| last.sizes.extend(sizes));
    }

    fn change(&self, change: impl FnOnce(&mut LastRead)) {
        let mut last = self.last();
        let kept = last.get_or_insert_with(|| read(&self.file));
        change(kept);
        if let Err(error) = write(&self.file, kept) {
            tracing::warn!(%error, "can't keep the ACP registry for later");
        }
    }

    fn last(&self) -> MutexGuard<'_, Option<LastRead>> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn is_checked_by(agent: &ListedAgent, sha256: &str) -> bool {
    matches!(&agent.get, Get::Archive { download, .. } if download.sha256 == sha256)
}

fn read(file: &Path) -> LastRead {
    let kept = fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<LastRead>(&bytes).ok());
    let mut last = kept.unwrap_or_default();
    last.agents.retain(ListedAgent::is_safe);
    last
}

fn write(file: &Path, last: &LastRead) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let bytes = serde_json::to_vec(last).map_err(std::io::Error::other)?;
    atomic::replace_file(file, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::installed::tests::acme;

    const NOW: &str = "2026-12-28T10:00:00Z";

    fn sha256_of(agent: &ListedAgent) -> String {
        match &agent.get {
            Get::Archive { download, .. } => download.sha256.clone(),
            _ => panic!("not an archive"),
        }
    }

    #[test]
    fn the_last_list_is_there_after_a_restart() {
        let cache = tempfile::tempdir().unwrap();
        let (agent, _) = acme("1.0.0");
        let catalog = Catalog::new(&cache.path().join("cache"));
        catalog.keep(vec![agent.clone()], NOW.to_string());
        catalog.keep_sizes(BTreeMap::from([(sha256_of(&agent), 45)]));
        let last = Catalog::new(&cache.path().join("cache")).last_read();
        assert_eq!(last.read_at.as_deref(), Some(NOW));
        assert_eq!(last.find("acme"), Some(&agent));
        assert_eq!(last.size_of(&agent), Some(45));
    }

    #[test]
    fn a_broken_file_is_an_empty_list() {
        let cache = tempfile::tempdir().unwrap();
        fs::write(cache.path().join(CATALOG_FILE), "{").unwrap();
        assert_eq!(Catalog::new(cache.path()).last_read(), LastRead::default());
    }

    #[test]
    fn sizes_go_with_the_downloads_they_belong_to() {
        let cache = tempfile::tempdir().unwrap();
        let catalog = Catalog::new(cache.path());
        let (agent, _) = acme("1.0.0");
        catalog.keep(vec![agent.clone()], NOW.to_string());
        catalog.keep_sizes(BTreeMap::from([(sha256_of(&agent), 45)]));
        catalog.keep(Vec::new(), NOW.to_string());
        assert!(catalog.last_read().sizes.is_empty());
    }
}
