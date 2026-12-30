use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use sha2::{Digest, Sha256};
use tako_protocol::worktree::FileStatus;

use super::MAX_FILES;
use crate::copies::LeftOut;
use crate::git::changes::{self, Change, Modes, SUBMODULE_MODE};
use crate::git::status::{self, Entry, Kind};
use crate::git::{Git, GitError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub is_gone: bool,
    pub head: String,
    pub files: BTreeMap<String, File>,
    pub uncommitted: BTreeMap<String, Uncommitted>,
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub change: Change,
    pub on_disk: Option<OnDisk>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uncommitted {
    state: String,
    on_disk: Option<OnDisk>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OnDisk {
    inode: u64,
    mode: u32,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

impl OnDisk {
    pub fn is_folder(self) -> bool {
        self.mode & u32::from(libc::S_IFMT) == u32::from(libc::S_IFDIR)
    }

    pub fn is_file(self) -> bool {
        self.mode & u32::from(libc::S_IFMT) == u32::from(libc::S_IFREG)
    }

    pub fn is_file_up_to(self, bytes: u64) -> bool {
        self.is_file() && self.size <= bytes
    }

    pub fn of(path: &Path) -> Option<OnDisk> {
        let metadata = fs::symlink_metadata(path).ok()?;
        Some(OnDisk {
            inode: metadata.ino(),
            mode: metadata.mode(),
            size: metadata.size(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        })
    }
}

impl Reading {
    pub fn gone() -> Reading {
        Reading {
            is_gone: true,
            ..Reading::default()
        }
    }

    pub fn of_your_folder(folder: &Path, changes: Vec<Change>, left_out: Vec<LeftOut>) -> Reading {
        Reading {
            files: on_disk(folder, changes),
            left_out,
            ..Reading::default()
        }
    }

    pub fn files_digest(&self) -> String {
        let digest = Sha256::digest(format!("{:?}", self.files));
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn is_uncommitted(&self, change: &Change) -> bool {
        let has_no_commits = self.head.is_empty();
        let has = |path: &String| self.uncommitted.contains_key(path);
        has_no_commits || has(&change.path) || change.old_path.as_ref().is_some_and(has)
    }
}

pub fn read(git: &Git, worktree: &Path, base: &str) -> Result<Reading, GitError> {
    if !worktree.is_dir() {
        return Ok(Reading::gone());
    }
    let status = status::read(git, worktree)?;
    let untracked = new_files(&status.entries);
    let changes = changes::since(git, worktree, base, &untracked)?;
    let changes = with_status(changes, &status.entries);
    Ok(Reading {
        is_gone: false,
        head: status.head,
        files: on_disk(worktree, changes),
        uncommitted: uncommitted(worktree, &status.entries),
        left_out: Vec::new(),
    })
}

fn on_disk(folder: &Path, changes: Vec<Change>) -> BTreeMap<String, File> {
    changes
        .into_iter()
        .map(|change| {
            let on_disk = OnDisk::of(&folder.join(&change.path));
            (change.path.clone(), File { change, on_disk })
        })
        .collect()
}

pub fn new_files(entries: &[Entry]) -> Vec<&str> {
    entries
        .iter()
        .filter(|entry| is_new_file(entry))
        .map(|entry| entry.path.as_str())
        .take(MAX_FILES)
        .collect()
}

fn is_new_file(entry: &Entry) -> bool {
    entry.kind == Kind::Untracked && !entry.path.ends_with('/')
}

fn with_status(mut changes: Vec<Change>, entries: &[Entry]) -> Vec<Change> {
    let conflicted: BTreeSet<&str> = entries
        .iter()
        .filter(|entry| entry.kind == Kind::Conflicted)
        .map(|entry| entry.path.as_str())
        .collect();
    for change in &mut changes {
        if conflicted.contains(change.path.as_str()) {
            change.status = FileStatus::Conflicted;
        }
    }
    let known: BTreeSet<String> = changes.iter().map(|change| change.path.clone()).collect();
    let not_in_the_diff = entries.iter().filter(|entry| !known.contains(&entry.path));
    changes.extend(not_in_the_diff.filter_map(change_the_diff_leaves_out));
    changes
}

fn change_the_diff_leaves_out(entry: &Entry) -> Option<Change> {
    let with_no_counts = Change::added_with_no_counts(entry.path.clone());
    match entry.kind {
        Kind::Untracked => Some(with_no_counts),
        Kind::Conflicted => Some(Change {
            status: FileStatus::Conflicted,
            ..with_no_counts
        }),
        Kind::Tracked if entry.is_dirty_only_inside_a_submodule() => Some(Change {
            status: FileStatus::Modified,
            modes: Modes {
                old: SUBMODULE_MODE.to_string(),
                new: SUBMODULE_MODE.to_string(),
            },
            submodule_commit: entry.commit_in_the_index().map(str::to_string),
            ..with_no_counts
        }),
        Kind::Tracked => None,
    }
}

fn uncommitted(worktree: &Path, entries: &[Entry]) -> BTreeMap<String, Uncommitted> {
    entries
        .iter()
        .flat_map(|entry| {
            std::iter::once(&entry.path)
                .chain(&entry.old_path)
                .map(|path| (path, &entry.state))
        })
        .map(|(path, state)| {
            let file = Uncommitted {
                state: state.clone(),
                on_disk: OnDisk::of(&worktree.join(path)),
            };
            (path.clone(), file)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn read_since(repo: &TestRepo, base: &str) -> Reading {
        read(&test_repo::git(), repo.path(), base).unwrap()
    }

    fn shown(reading: &Reading) -> Vec<(&str, FileStatus, bool)> {
        reading
            .files
            .values()
            .map(|file| {
                (
                    file.change.path.as_str(),
                    file.change.status,
                    reading.is_uncommitted(&file.change),
                )
            })
            .collect()
    }

    #[test]
    fn holds_what_changed_since_the_base_committed_or_not() {
        let repo = TestRepo::with_a_commit();
        let base = repo.git(&["rev-parse", "HEAD"]);
        repo.write("committed.txt", "one\n");
        let head = repo.commit("Second");
        repo.write("README.md", "# changed\n");
        repo.write("src/new.txt", "new\n");
        let reading = read_since(&repo, &base);
        assert_eq!(reading.head, head);
        assert_eq!(
            shown(&reading),
            [
                ("README.md", FileStatus::Modified, true),
                ("committed.txt", FileStatus::Added, false),
                ("src/new.txt", FileStatus::Added, true),
            ]
        );
    }

    #[test]
    fn a_change_that_goes_back_to_the_base_is_still_uncommitted() {
        let repo = TestRepo::with_a_commit();
        let base = repo.git(&["rev-parse", "HEAD"]);
        repo.write("README.md", "# changed\n");
        repo.commit("Second");
        repo.write("README.md", "# api\n");
        let reading = read_since(&repo, &base);
        assert!(reading.files.is_empty());
        assert!(reading.uncommitted.contains_key("README.md"));
    }

    #[test]
    fn a_repo_inside_the_worktree_is_one_added_entry() {
        let repo = TestRepo::with_a_commit();
        repo.write("inner/README.md", "# inner\n");
        test_repo::git_in(&repo.path().join("inner"), &["init", "-q"]);
        assert_eq!(
            shown(&read_since(&repo, "HEAD")),
            [("inner/", FileStatus::Added, true)]
        );
    }

    #[test]
    fn a_submodule_with_changes_inside_is_one_modified_entry() {
        let repo = TestRepo::with_a_submodule("mod");
        assert!(read_since(&repo, "HEAD").files.is_empty());
        repo.write("mod/README.md", "# changed\n");
        let reading = read_since(&repo, "HEAD");
        assert_eq!(shown(&reading), [("mod", FileStatus::Modified, true)]);
        let change = &reading.files["mod"].change;
        assert!(change.is_submodule());
        let commit = test_repo::git_in(&repo.path().join("mod"), &["rev-parse", "HEAD"]);
        assert_eq!(change.submodule_commit, Some(commit));
    }

    #[test]
    fn a_conflict_shows_as_conflicted() {
        let repo = TestRepo::with_a_conflict_in("README.md");
        assert_eq!(
            shown(&read_since(&repo, "HEAD")),
            [("README.md", FileStatus::Conflicted, true)]
        );
    }

    #[test]
    fn an_edit_that_keeps_the_counts_changes_the_reading() {
        let repo = TestRepo::with_a_commit();
        repo.write("README.md", "# one\n");
        let first = read_since(&repo, "HEAD");
        assert_eq!(read_since(&repo, "HEAD"), first);
        repo.write("README.md", "# two\n");
        assert_ne!(read_since(&repo, "HEAD"), first);
    }

    #[test]
    fn a_missing_folder_is_gone() {
        let missing = Path::new("/no/such/worktree");
        let reading = read(&test_repo::git(), missing, "HEAD").unwrap();
        assert!(reading.is_gone);
    }
}
