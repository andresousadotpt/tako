use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use notify_debouncer_full::DebounceEventResult;
use notify_debouncer_full::notify::{self, EventKind, RecursiveMode};

use super::handoffs::STORY_FILE;
use super::pending::Pending;
use crate::copies::is_never_looked_in;
use crate::copies::scope::Scope;
use crate::git::Git;
use crate::git::ignored::{ignored, ignores_all};
use crate::watcher::{CodeWatcher, watch_code};

const GIT_FILE: &str = ".git";
const GITIGNORE: &str = ".gitignore";

struct Filter {
    git: Git,
    worktree: PathBuf,
    git_folder: PathBuf,
}

struct PlainFilter {
    store: Git,
    folder: PathBuf,
}

pub fn worktree(git: Git, worktree: &Path, pending: Arc<Pending>) -> notify::Result<CodeWatcher> {
    let worktree = fs::canonicalize(worktree)?;
    let git_folder = git_folder(&git, &worktree)?;
    let filter = Filter {
        git,
        worktree: worktree.clone(),
        git_folder: git_folder.clone(),
    };
    let mut watcher = watch_code(move |events| {
        if filter.is_a_change(&events) {
            pending.add(Scope::Everything);
        }
    })?;
    watcher.watch(&worktree, RecursiveMode::Recursive)?;
    watcher.watch(&git_folder, RecursiveMode::Recursive)?;
    Ok(watcher)
}

pub fn plain_folder(
    store: Git,
    folder: &Path,
    pending: Arc<Pending>,
) -> notify::Result<CodeWatcher> {
    let folder = fs::canonicalize(folder)?;
    let filter = PlainFilter {
        store,
        folder: folder.clone(),
    };
    let mut watcher = watch_code(move |events| {
        if let Some(scope) = filter.scope_of(&events) {
            pending.add(scope);
        }
    })?;
    watcher.watch(&folder, RecursiveMode::Recursive)?;
    Ok(watcher)
}

fn git_folder(git: &Git, worktree: &Path) -> notify::Result<PathBuf> {
    let folder = git
        .read_line(worktree, &["rev-parse", "--absolute-git-dir"])
        .map_err(|error| notify::Error::generic(&error.to_string()))?;
    Ok(fs::canonicalize(folder)?)
}

fn changed_paths(events: &DebounceEventResult) -> Option<BTreeSet<&PathBuf>> {
    let events = events.as_ref().ok()?;
    if events.iter().any(|event| event.need_rescan()) {
        return None;
    }
    Some(
        events
            .iter()
            .filter(|event| !matches!(event.kind, EventKind::Access(_)))
            .flat_map(|event| &event.paths)
            .collect(),
    )
}

impl Filter {
    fn is_a_change(&self, events: &DebounceEventResult) -> bool {
        let Some(paths) = changed_paths(events) else {
            return true;
        };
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

impl PlainFilter {
    fn scope_of(&self, events: &DebounceEventResult) -> Option<Scope> {
        let Some(paths) = changed_paths(events) else {
            return Some(Scope::Everything);
        };
        if !paths.is_empty() && !self.folder.is_dir() {
            return Some(Scope::Everything);
        }
        let relative = paths
            .iter()
            .filter_map(|path| path.strip_prefix(&self.folder).ok());
        let changed: BTreeSet<&Path> = relative.filter_map(what_changed).collect();
        if changed.is_empty() {
            return None;
        }
        let scope = Scope::only(changed.iter().map(|path| path.to_path_buf()));
        if scope == Scope::Everything {
            return Some(scope);
        }
        let asked: Vec<&str> = changed.iter().filter_map(|path| path.to_str()).collect();
        let ignored = ignored(&self.store, &self.folder, &asked).unwrap_or_default();
        let ignored: BTreeSet<&Path> = ignored.iter().map(Path::new).collect();
        let seen = changed.iter().filter(|path| !ignored.contains(*path));
        let seen: Vec<PathBuf> = seen.map(|path| path.to_path_buf()).collect();
        (!seen.is_empty()).then(|| Scope::only(seen))
    }
}

fn what_changed(path: &Path) -> Option<&Path> {
    let folder = path.parent()?;
    if folder
        .components()
        .any(|part| is_never_looked_in(part.as_os_str()))
    {
        return None;
    }
    let name = path.file_name()?;
    if name == GIT_FILE {
        return Some(folder).filter(|folder| !folder.as_os_str().is_empty());
    }
    Some(if name == GITIGNORE { folder } else { path })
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

    struct Course {
        _store: TestRepo,
        folder: tempfile::TempDir,
        filter: PlainFilter,
    }

    impl Course {
        fn new() -> Course {
            let store = TestRepo::bare();
            let folder = tempfile::tempdir().unwrap();
            fs::write(folder.path().join(".gitignore"), "out/\n").unwrap();
            fs::create_dir(folder.path().join("out")).unwrap();
            Course {
                filter: PlainFilter {
                    store: test_repo::git().with_store(store.path(), folder.path()),
                    folder: folder.path().to_path_buf(),
                },
                folder,
                _store: store,
            }
        }

        fn scope_of(&self, paths: &[&str]) -> Option<Scope> {
            let events = paths.iter().map(|path| DebouncedEvent {
                event: Event::new(EventKind::Modify(ModifyKind::Any))
                    .add_path(self.folder.path().join(path)),
                time: Instant::now(),
            });
            self.filter.scope_of(&Ok(events.collect()))
        }
    }

    fn only(paths: &[&str]) -> Option<Scope> {
        Some(Scope::only(paths.iter().map(PathBuf::from)))
    }

    #[test]
    fn a_plain_folder_reads_only_what_changed() {
        let course = Course::new();
        assert_eq!(
            course.scope_of(&["notes.md", "out/a.log", "week-1/b.md"]),
            only(&["notes.md", "week-1/b.md"])
        );
        let nothing_to_read = [
            "",
            "out/a.log",
            ".git",
            ".git/index",
            "node_modules/a/b.js",
            "week-1/old/.git/index",
        ];
        for path in nothing_to_read {
            assert_eq!(course.scope_of(&[path]), None, "{path}");
        }
    }

    #[test]
    fn a_new_repo_and_new_ignore_rules_read_their_folder() {
        let course = Course::new();
        assert_eq!(course.scope_of(&["old/.git"]), only(&["old"]));
        assert_eq!(course.scope_of(&["old/.gitignore"]), only(&["old"]));
        assert_eq!(course.scope_of(&[".gitignore"]), Some(Scope::Everything));
    }

    #[test]
    fn lost_events_and_a_gone_folder_read_everything() {
        let course = Course::new();
        let lost = Err(vec![notify::Error::generic("lost")]);
        assert_eq!(course.filter.scope_of(&lost), Some(Scope::Everything));
        fs::remove_dir_all(course.folder.path()).unwrap();
        assert_eq!(course.scope_of(&["notes.md"]), Some(Scope::Everything));
    }
}
