use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use notify_debouncer_full::notify::{self, EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{Config, DebounceEventResult, Debouncer, NoCache, new_debouncer_opt};
use tokio::sync::Notify;

use super::handoffs::STORY_FILE;
use crate::git::Git;
use crate::git::ignored::ignores_all;
use crate::watcher::DEBOUNCE;

const GIT_FILE: &str = ".git";

pub type WorktreeWatcher = Debouncer<RecommendedWatcher, NoCache>;

struct Filter {
    git: Git,
    worktree: PathBuf,
    git_folder: PathBuf,
}

pub fn watch(git: Git, worktree: &Path, changed: Arc<Notify>) -> notify::Result<WorktreeWatcher> {
    let worktree = fs::canonicalize(worktree)?;
    let git_folder = git_folder(&git, &worktree)?;
    let filter = Filter {
        git,
        worktree: worktree.clone(),
        git_folder: git_folder.clone(),
    };
    let config = Config::default()
        .with_timeout(DEBOUNCE)
        .with_notify_config(notify::Config::default().with_follow_symlinks(false));
    let handler = move |events: DebounceEventResult| {
        if filter.is_a_change(&events) {
            changed.notify_one();
        }
    };
    let mut watcher = new_debouncer_opt::<_, RecommendedWatcher, _>(config, handler, NoCache)?;
    watcher.watch(&worktree, RecursiveMode::Recursive)?;
    watcher.watch(&git_folder, RecursiveMode::Recursive)?;
    Ok(watcher)
}

fn git_folder(git: &Git, worktree: &Path) -> notify::Result<PathBuf> {
    let folder = git
        .read_line(worktree, &["rev-parse", "--absolute-git-dir"])
        .map_err(|error| notify::Error::generic(&error.to_string()))?;
    Ok(fs::canonicalize(folder)?)
}

impl Filter {
    fn is_a_change(&self, events: &DebounceEventResult) -> bool {
        let Ok(events) = events else {
            return true;
        };
        if events.iter().any(|event| event.need_rescan()) {
            return true;
        }
        let paths: BTreeSet<&PathBuf> = events
            .iter()
            .filter(|event| !matches!(event.kind, EventKind::Access(_)))
            .flat_map(|event| &event.paths)
            .collect();
        paths.iter().any(|path| path.starts_with(&self.git_folder))
            || paths.contains(&self.worktree.join(STORY_FILE))
            || self.has_a_file_git_sees(&paths)
    }

    fn has_a_file_git_sees(&self, paths: &BTreeSet<&PathBuf>) -> bool {
        let relative: Vec<&str> = paths
            .iter()
            .filter_map(|path| path.strip_prefix(&self.worktree).ok())
            .filter_map(Path::to_str)
            .filter(|path| !path.is_empty() && *path != GIT_FILE)
            .collect();
        !relative.is_empty() && !ignores_all(&self.git, &self.worktree, &relative)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use notify_debouncer_full::DebouncedEvent;
    use notify_debouncer_full::notify::Event;
    use notify_debouncer_full::notify::event::{AccessKind, Flag, ModifyKind};

    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn filter(repo: &TestRepo) -> Filter {
        let worktree = fs::canonicalize(repo.path()).unwrap();
        Filter {
            git: test_repo::git(),
            git_folder: worktree.join(".git"),
            worktree,
        }
    }

    fn events(filter: &Filter, kind: EventKind, paths: &[&str]) -> DebounceEventResult {
        let events = paths.iter().map(|path| DebouncedEvent {
            event: Event::new(kind).add_path(filter.worktree.join(path)),
            time: Instant::now(),
        });
        Ok(events.collect())
    }

    fn edited(filter: &Filter, paths: &[&str]) -> bool {
        filter.is_a_change(&events(filter, EventKind::Modify(ModifyKind::Any), paths))
    }

    fn repo() -> TestRepo {
        let repo = TestRepo::with_a_commit();
        repo.write(".gitignore", "target/\n");
        repo.write("target/app", "built\n");
        repo
    }

    #[test]
    fn an_edit_in_the_worktree_is_a_change() {
        let repo = repo();
        assert!(edited(&filter(&repo), &["target/app", "src/new.txt"]));
    }

    #[test]
    fn an_ignored_file_and_the_folder_itself_are_no_change() {
        let repo = repo();
        assert!(!edited(&filter(&repo), &["target/app", ""]));
        assert!(!edited(&filter(&repo), &[]));
    }

    #[test]
    fn the_story_file_is_a_change_and_other_handoff_files_arent() {
        let repo = repo();
        repo.write(".tako/handoffs/.gitignore", "*\n");
        let filter = filter(&repo);
        assert!(edited(&filter, &[STORY_FILE]));
        assert!(!edited(&filter, &[".tako/handoffs/writer-1.md"]));
    }

    #[test]
    fn a_commit_is_a_change() {
        let repo = repo();
        assert!(edited(&filter(&repo), &[".git/logs/HEAD"]));
    }

    #[test]
    fn reading_a_file_is_no_change() {
        let repo = repo();
        let filter = filter(&repo);
        let read = events(&filter, EventKind::Access(AccessKind::Read), &["README.md"]);
        assert!(!filter.is_a_change(&read));
    }

    #[test]
    fn lost_events_and_errors_are_a_change() {
        let repo = repo();
        let filter = filter(&repo);
        let lost = DebouncedEvent {
            event: Event::new(EventKind::Other).set_flag(Flag::Rescan),
            time: Instant::now(),
        };
        assert!(filter.is_a_change(&Ok(vec![lost])));
        assert!(filter.is_a_change(&Err(vec![notify::Error::generic("lost")])));
    }
}
