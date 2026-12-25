pub mod change;
pub mod check;
pub mod diff;
pub mod digest;
pub mod files;
pub mod history;
pub mod links;
pub mod record;
pub mod shown;
pub mod summary;
pub mod watch;
pub mod worktree;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tako_protocol::arm::ArmId;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::storage::RepoId;
use tako_protocol::trust::{ArmConfig, TrustState};

use self::watch::FolderWatcher;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub repo: Option<RepoId>,
    pub state: TrustState,
    pub digest: String,
}

#[derive(Default)]
pub struct Trust {
    known: Mutex<HashMap<PathBuf, Known>>,
    arms: Mutex<HashMap<ArmId, ArmConfig>>,
    records: Mutex<()>,
    watcher: Mutex<Option<FolderWatcher>>,
}

impl Trust {
    pub fn known(&self, folder: &Path) -> Option<Known> {
        locked(&self.known).get(folder).cloned()
    }

    pub fn repo_or_folder(&self, folder: &Path) -> RepoOrFolder {
        self.known(folder)
            .map(|known| RepoOrFolder::of(known.repo.as_ref()))
            .unwrap_or_default()
    }

    pub fn remember(&self, folder: &Path, known: Known) -> Option<Known> {
        locked(&self.known).insert(folder.to_path_buf(), known)
    }

    pub fn forget(&self, folder: &Path) {
        locked(&self.known).remove(folder);
        if let Some(watcher) = locked(&self.watcher).as_mut() {
            watcher.remove(folder);
        }
    }

    pub fn known_folders(&self) -> Vec<(PathBuf, Option<RepoId>)> {
        locked(&self.known)
            .iter()
            .map(|(folder, known)| (folder.clone(), known.repo.clone()))
            .collect()
    }

    pub fn is_trusted(&self, folder: &Path) -> bool {
        self.known(folder)
            .is_some_and(|known| lets_config_run(known.state))
    }

    pub fn not_trusted(&self, folders: &[PathBuf]) -> Vec<PathBuf> {
        folders
            .iter()
            .filter(|folder| !self.is_trusted(folder))
            .cloned()
            .collect()
    }

    pub fn arm_config(&self, arm: &ArmId) -> ArmConfig {
        locked(&self.arms).get(arm).copied().unwrap_or_default()
    }

    pub fn set_arm_config(&self, arm: &ArmId, config: ArmConfig) -> bool {
        let previous = locked(&self.arms).insert(arm.clone(), config);
        previous.unwrap_or_default() != config
    }

    pub fn change_records<T>(&self, change: impl FnOnce() -> T) -> T {
        let _one_at_a_time = locked(&self.records);
        change()
    }

    pub fn follow_links(&self, folder: &Path, linked: &[PathBuf]) {
        if let Some(watcher) = locked(&self.watcher).as_ref() {
            watcher.follow_links(folder, linked);
        }
    }

    pub fn watch(
        &self,
        folder: &Path,
        agent_paths: &[String],
        start: impl FnOnce() -> Option<FolderWatcher>,
    ) {
        let mut watcher = locked(&self.watcher);
        if watcher.is_none() {
            *watcher = start();
        }
        if let Some(watcher) = watcher.as_mut() {
            watcher.add(folder, agent_paths);
        }
    }
}

pub fn lets_config_run(state: TrustState) -> bool {
    matches!(state, TrustState::Trusted | TrustState::None)
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(state: TrustState) -> Known {
        Known {
            repo: Some(RepoId("github.com/acme/api".to_string())),
            state,
            digest: "3f1c".to_string(),
        }
    }

    #[test]
    fn a_folder_is_trusted_only_after_a_check_says_so() {
        let trust = Trust::default();
        let folder = Path::new("/repos/api");
        assert!(!trust.is_trusted(folder));
        trust.remember(folder, known(TrustState::Changed));
        assert!(!trust.is_trusted(folder));
        trust.remember(folder, known(TrustState::Trusted));
        assert!(trust.is_trusted(folder));
    }

    #[test]
    fn a_folder_is_a_repo_until_a_check_says_it_isnt() {
        let trust = Trust::default();
        let folder = Path::new("/course");
        assert_eq!(trust.repo_or_folder(folder), RepoOrFolder::Repo);
        trust.remember(folder, known(TrustState::Trusted));
        assert_eq!(trust.repo_or_folder(folder), RepoOrFolder::Repo);
        let plain = Known {
            repo: Some(RepoId("folder/9f2c".to_string())),
            ..known(TrustState::Trusted)
        };
        trust.remember(folder, plain);
        assert_eq!(trust.repo_or_folder(folder), RepoOrFolder::Folder);
    }

    #[test]
    fn a_folder_with_no_config_counts_as_trusted() {
        let trust = Trust::default();
        let folder = Path::new("/repos/api");
        trust.remember(folder, known(TrustState::None));
        assert!(trust.is_trusted(folder));
        trust.remember(folder, known(TrustState::Untrusted));
        assert!(!trust.is_trusted(folder));
    }

    #[test]
    fn a_forgotten_folder_isnt_trusted() {
        let trust = Trust::default();
        let folder = Path::new("/scratch/session");
        trust.remember(folder, known(TrustState::Trusted));
        trust.forget(folder);
        assert!(!trust.is_trusted(folder));
        assert!(trust.known_folders().is_empty());
    }

    #[test]
    fn lists_each_session_folder_you_havent_trusted() {
        let trust = Trust::default();
        let api = PathBuf::from("/repos/api");
        let web = PathBuf::from("/repos/web");
        trust.remember(&api, known(TrustState::Trusted));
        let folders = [api, web.clone()];
        assert_eq!(trust.not_trusted(&folders), [web]);
        trust.remember(&folders[1], known(TrustState::Trusted));
        assert!(trust.not_trusted(&folders).is_empty());
    }
}
