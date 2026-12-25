use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use notify_debouncer_full::notify::{self, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use tokio::sync::mpsc::UnboundedSender;

use super::files::{is_config_path, is_linked_path};
use crate::watcher::DEBOUNCE;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Watched {
    folder: PathBuf,
    real: PathBuf,
    agent_paths: Vec<String>,
    linked: Vec<PathBuf>,
}

impl Watched {
    fn is_touched_by(&self, path: &Path) -> bool {
        is_config_path(&self.real, path, &self.agent_paths)
            || is_config_path(&self.folder, path, &self.agent_paths)
            || is_linked_path(&self.real, path, &self.linked)
    }
}

pub struct FolderWatcher {
    debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
    watched: Arc<Mutex<Vec<Watched>>>,
}

impl FolderWatcher {
    pub fn start(changed: UnboundedSender<PathBuf>) -> notify::Result<FolderWatcher> {
        let watched: Arc<Mutex<Vec<Watched>>> = Arc::default();
        let seen = Arc::clone(&watched);
        let debouncer = new_debouncer(DEBOUNCE, None, move |result: DebounceEventResult| {
            for folder in touched(&locked(&seen), &result) {
                let _ = changed.send(folder);
            }
        })?;
        Ok(FolderWatcher { debouncer, watched })
    }

    pub fn add(&mut self, folder: &Path, agent_paths: &[String]) {
        let Ok(real) = fs::canonicalize(folder) else {
            return;
        };
        if let Some(watched) = locked(&self.watched)
            .iter_mut()
            .find(|watched| watched.real == real)
        {
            watched.agent_paths = agent_paths.to_vec();
            return;
        }
        if let Err(error) = self.debouncer.watch(&real, RecursiveMode::Recursive) {
            tracing::warn!(folder = %folder.display(), %error, "can't watch the repo's config");
            return;
        }
        locked(&self.watched).push(Watched {
            folder: folder.to_path_buf(),
            real,
            agent_paths: agent_paths.to_vec(),
            linked: Vec::new(),
        });
    }

    pub fn remove(&mut self, folder: &Path) {
        let mut watched = locked(&self.watched);
        let Some(index) = watched.iter().position(|watched| watched.folder == folder) else {
            return;
        };
        let real = watched.swap_remove(index).real;
        drop(watched);
        if let Err(error) = self.debouncer.unwatch(&real) {
            tracing::debug!(folder = %folder.display(), %error, "the folder wasn't watched");
        }
    }

    pub fn follow_links(&self, folder: &Path, linked: &[PathBuf]) {
        let Ok(real) = fs::canonicalize(folder) else {
            return;
        };
        if let Some(watched) = locked(&self.watched)
            .iter_mut()
            .find(|watched| watched.real == real)
        {
            watched.linked = linked.to_vec();
        }
    }
}

fn touched(watched: &[Watched], result: &DebounceEventResult) -> Vec<PathBuf> {
    let events = match result {
        Ok(events) if !events.iter().any(|event| event.need_rescan()) => events,
        _ => {
            return watched
                .iter()
                .map(|watched| watched.folder.clone())
                .collect();
        }
    };
    watched
        .iter()
        .filter(|watched| {
            events
                .iter()
                .flat_map(|event| event.paths.iter())
                .any(|path| watched.is_touched_by(path))
        })
        .map(|watched| watched.folder.clone())
        .collect()
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watched() -> Watched {
        Watched {
            folder: PathBuf::from("/var/repos/api"),
            real: PathBuf::from("/private/var/repos/api"),
            agent_paths: vec![".claude/settings.json".to_string()],
            linked: vec![PathBuf::from("/private/var/repos/api/.agents/skills")],
        }
    }

    #[test]
    fn a_change_in_tako_or_the_mcp_list_touches_the_folder() {
        let watched = watched();
        assert!(watched.is_touched_by(Path::new("/private/var/repos/api/.tako/bots/a.md")));
        assert!(watched.is_touched_by(Path::new("/var/repos/api/.agents/mcp.json")));
        assert!(watched.is_touched_by(Path::new("/private/var/repos/api/.agents")));
    }

    #[test]
    fn a_change_in_an_agents_config_touches_the_folder() {
        let watched = watched();
        assert!(watched.is_touched_by(Path::new("/private/var/repos/api/.claude/settings.json")));
        assert!(!watched.is_touched_by(Path::new("/private/var/repos/api/.claude/rules/style.md")));
    }

    #[test]
    fn a_change_behind_a_followed_link_touches_the_folder() {
        let watched = watched();
        assert!(watched.is_touched_by(Path::new(
            "/private/var/repos/api/.agents/skills/a/SKILL.md"
        )));
        assert!(watched.is_touched_by(Path::new("/private/var/repos/api/.agents")));
        assert!(!watched.is_touched_by(Path::new("/private/var/repos/api")));
    }

    #[test]
    fn a_change_in_the_code_doesnt_touch_the_folder() {
        let watched = watched();
        assert!(!watched.is_touched_by(Path::new("/private/var/repos/api/src/main.rs")));
        assert!(!watched.is_touched_by(Path::new("/private/var/repos/api/.agents/rules/a.md")));
    }
}
