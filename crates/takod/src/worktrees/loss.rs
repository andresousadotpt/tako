use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::Path;

use tako_protocol::session::{GoneRepo, SubmoduleCommits, UncommittedWorktree};

use super::MAX_FILES;
use super::handoffs::is_handoff;
use super::place::{self, Place};
use super::reading::{self, OnDisk};
use super::record::{self, Record};
use super::remove::Removal;
use crate::git::inside_submodule::InsideSubmodule;
use crate::git::status::{self, Status};
use crate::git::submodules::{self, NotPushed, Parent};
use crate::git::{Git, GitError, changes};

const FINDER_FILE: &str = ".DS_Store";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loss {
    Nothing,
    Work(UncommittedWorktree),
    Unchecked(GoneRepo),
}

pub fn of(git: &Git, removal: &Removal) -> Result<Loss, GitError> {
    let place = place::of(removal)?;
    match place {
        Place::Elsewhere => Ok(Loss::Nothing),
        Place::Missing | Place::Empty => record::of(git, removal)?
            .map_or(Ok(Loss::Nothing), |record| {
                kept_by_git(git, removal, record)
            }),
        Place::Worktree { .. } if place.lost_its_repo(&removal.folder) => {
            Ok(Loss::Unchecked(GoneRepo {
                repo: removal.repo.clone(),
                folder: removal.folder.clone(),
            }))
        }
        Place::Worktree { .. } => in_the_worktree(git, removal),
    }
}

fn kept_by_git(git: &Git, removal: &Removal, record: Record) -> Result<Loss, GitError> {
    let parent = Parent {
        folder: &removal.folder,
        tips: vec![branch_of(removal), record.head()],
        git_dir: record.folder,
        base: &removal.base,
        checked_out: &[],
    };
    let work = Work {
        submodules: submodules::not_pushed(git, &parent)?,
        ..Work::default()
    };
    loss(removal, work)
}

fn in_the_worktree(git: &Git, removal: &Removal) -> Result<Loss, GitError> {
    let worktree = &removal.worktree;
    let status = status::read_with_ignored(git, worktree)?;
    let checked_out = submodules::checked_out(git, worktree)?;
    let mut files = paths_not_committed(&status);
    let mut ignored: Vec<String> = files_that_count(&status.ignored)
        .filter(|path| !is_handoff(path))
        .cloned()
        .collect();
    for submodule in &checked_out {
        let folder = worktree.join(submodule);
        let inside = InsideSubmodule::of(git, &folder)?;
        let inside = status::read_with_ignored(inside.git(), &folder)?;
        ignored.extend(files_that_count(&inside.ignored).map(|path| format!("{submodule}/{path}")));
        if !inside.entries.is_empty() && !is_listed(submodule, &files) {
            files.push(submodule.clone());
        }
    }
    files.sort();
    ignored.sort();
    let parent = Parent {
        folder: worktree,
        git_dir: submodules::git_dir(git, worktree)?,
        tips: vec!["HEAD".to_string(), branch_of(removal)],
        base: &removal.base,
        checked_out: &checked_out,
    };
    let submodules = submodules::not_pushed(git, &parent)?;
    let lines = lines(git, removal, &status)?;
    let work = Work {
        status,
        files,
        ignored,
        submodules,
        lines,
    };
    loss(removal, work)
}

fn branch_of(removal: &Removal) -> String {
    format!("refs/heads/{}", removal.branch)
}

fn is_listed(submodule: &str, files: &[String]) -> bool {
    Path::new(submodule)
        .ancestors()
        .any(|folder| files.iter().any(|file| Path::new(file) == folder))
}

#[derive(Default)]
struct Work {
    status: Status,
    files: Vec<String>,
    ignored: Vec<String>,
    submodules: Vec<NotPushed>,
    lines: (u32, u32),
}

fn loss(removal: &Removal, work: Work) -> Result<Loss, GitError> {
    if work.files.is_empty() && work.ignored.is_empty() && work.submodules.is_empty() {
        return Ok(Loss::Nothing);
    }
    let revision = revision(&removal.worktree, &work).map_err(GitError::Files)?;
    let (added, removed) = work.lines;
    Ok(Loss::Work(UncommittedWorktree {
        worktree: removal.worktree.clone(),
        repo: removal.repo.clone(),
        revision,
        more_files: more_than_shown(&work.files),
        files: work.files.into_iter().take(MAX_FILES).collect(),
        added,
        removed,
        more_ignored: more_than_shown(&work.ignored),
        ignored: work.ignored.into_iter().take(MAX_FILES).collect(),
        submodules: work.submodules.into_iter().map(commits_of).collect(),
    }))
}

fn commits_of(submodule: NotPushed) -> SubmoduleCommits {
    SubmoduleCommits {
        commits: u32::try_from(submodule.commits.len()).unwrap_or(u32::MAX),
        path: submodule.path,
    }
}

fn paths_not_committed(status: &Status) -> Vec<String> {
    let mut paths: Vec<String> = status
        .entries
        .iter()
        .flat_map(|entry| std::iter::once(&entry.path).chain(&entry.old_path))
        .cloned()
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

fn files_that_count(ignored: &[String]) -> impl Iterator<Item = &String> {
    ignored
        .iter()
        .filter(|path| !path.ends_with('/') && path.rsplit('/').next() != Some(FINDER_FILE))
}

fn lines(git: &Git, removal: &Removal, status: &Status) -> Result<(u32, u32), GitError> {
    if status.entries.is_empty() {
        return Ok((0, 0));
    }
    let head = if status.head.is_empty() {
        &removal.base
    } else {
        &status.head
    };
    let untracked = reading::new_files(&status.entries);
    let changes = changes::since(git, &removal.worktree, head, &untracked)?;
    Ok(changes.iter().fold((0, 0), |(added, removed), change| {
        (added + change.added, removed + change.removed)
    }))
}

fn more_than_shown(files: &[String]) -> u32 {
    u32::try_from(files.len().saturating_sub(MAX_FILES)).unwrap_or(u32::MAX)
}

fn revision(worktree: &Path, work: &Work) -> io::Result<u64> {
    let mut hasher = DefaultHasher::new();
    work.status.head.hash(&mut hasher);
    for entry in &work.status.entries {
        entry.state.hash(&mut hasher);
    }
    for path in work.files.iter().chain(&work.ignored) {
        note(&worktree.join(path), &mut hasher)?;
    }
    for submodule in &work.submodules {
        submodule.path.hash(&mut hasher);
        submodule.commits.hash(&mut hasher);
    }
    Ok(hasher.finish())
}

fn note(path: &Path, hasher: &mut DefaultHasher) -> io::Result<()> {
    path.hash(hasher);
    let on_disk = OnDisk::of(path);
    on_disk.hash(hasher);
    if on_disk.is_some_and(OnDisk::is_folder) {
        let mut inside = fs::read_dir(path)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<_>>>()?;
        inside.sort();
        for path in inside {
            note(&path, hasher)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod submodule_tests;

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::super::test_worktree::{TestWorktree, set_mode};
    use super::*;
    use crate::git::test_repo::git_in;

    fn loss(setup: &TestWorktree) -> Loss {
        of(&setup.takods_git(), &setup.removal).unwrap()
    }

    fn work_in(setup: &TestWorktree) -> UncommittedWorktree {
        match loss(setup) {
            Loss::Work(work) => work,
            other => panic!("no work to lose: {other:?}"),
        }
    }

    fn revision_after(setup: &TestWorktree, change: impl FnOnce()) -> (u64, u64) {
        let before = work_in(setup).revision;
        assert_eq!(work_in(setup).revision, before);
        change();
        (before, work_in(setup).revision)
    }

    #[test]
    fn a_clean_worktree_loses_nothing() {
        let setup = TestWorktree::new();
        setup.write("notes.txt", "one\n");
        setup.commit("Notes");
        assert_eq!(loss(&setup), Loss::Nothing);
    }

    #[test]
    fn the_lines_count_from_the_last_commit() {
        let setup = TestWorktree::new();
        setup.write("committed.txt", "one\ntwo\nthree\n");
        setup.commit("Committed");
        setup.write("README.md", "# changed\n");
        setup.write("new.txt", "one\ntwo\n");
        let work = work_in(&setup);
        assert_eq!(work.files, ["README.md", "new.txt"]);
        assert_eq!((work.added, work.removed), (3, 1));
        assert!(work.ignored.is_empty());
        assert_eq!(work.repo, setup.removal.repo);
    }

    #[test]
    fn ignored_files_count_and_ignored_folders_dont() {
        let setup = TestWorktree::new();
        setup.ignore("node_modules/\n.env*\n");
        setup.write("node_modules/net/index.js", "built\n");
        assert_eq!(loss(&setup), Loss::Nothing);
        setup.write(".env", "TOKEN=example\n");
        setup.write("config/.env.local", "TOKEN=example\n");
        let work = work_in(&setup);
        assert!(work.files.is_empty());
        assert_eq!(work.ignored, [".env", "config/.env.local"]);
        assert_eq!((work.added, work.removed), (0, 0));
    }

    #[test]
    fn an_ignored_ds_store_doesnt_count_and_files_like_it_do() {
        let setup = TestWorktree::new();
        setup.ignore(".DS_Store*\n*.DS_Store\n");
        setup.write(".DS_Store", "finder\n");
        setup.write("src/.DS_Store", "finder\n");
        assert_eq!(loss(&setup), Loss::Nothing);
        setup.write("src/.DS_Store.txt", "mine\n");
        setup.write("src/my.DS_Store", "mine\n");
        assert_eq!(
            work_in(&setup).ignored,
            ["src/.DS_Store.txt", "src/my.DS_Store"]
        );
        let (before, after) = revision_after(&setup, || setup.write(".DS_Store", "changed\n"));
        assert_eq!(before, after);
    }

    #[test]
    fn handoff_files_dont_count() {
        let setup = TestWorktree::new();
        setup.write(".tako/handoffs/story.yaml", "main: [README.md]\n");
        assert_eq!(loss(&setup), Loss::Nothing);
        setup.ignore(".env\n");
        setup.write(".env", "TOKEN=example\n");
        assert_eq!(work_in(&setup).ignored, [".env"]);
        let (before, after) = revision_after(&setup, || {
            setup.write(".tako/handoffs/story.yaml", "main: []\n");
        });
        assert_eq!(before, after);
    }

    #[test]
    fn a_handoff_file_git_doesnt_ignore_is_a_change_like_any_other() {
        let setup = TestWorktree::new();
        setup.write(".tako/handoffs/.gitignore", "*.yaml\n.gitignore\n");
        setup.write(".tako/handoffs/writer-1.md", "## Summary\n");
        assert_eq!(work_in(&setup).files, [".tako/handoffs/writer-1.md"]);
    }

    #[test]
    fn a_ds_store_git_doesnt_ignore_is_a_change_like_any_other() {
        let setup = TestWorktree::new();
        setup.write(".DS_Store", "finder\n");
        assert_eq!(work_in(&setup).files, [".DS_Store"]);
    }

    #[test]
    fn an_ignored_symlink_to_a_folder_is_one_file() {
        let setup = TestWorktree::new();
        let yours = tempfile::tempdir().unwrap();
        fs::write(yours.path().join("mine.txt"), "mine\n").unwrap();
        setup.ignore("node_modules\n");
        symlink(yours.path(), setup.path().join("node_modules")).unwrap();
        assert_eq!(work_in(&setup).ignored, ["node_modules"]);
        let mine = yours.path().join("mine.txt");
        let (before, after) = revision_after(&setup, || fs::write(mine, "changed\n").unwrap());
        assert_eq!(before, after);
    }

    #[test]
    fn the_revision_follows_ignored_files() {
        let setup = TestWorktree::new();
        setup.ignore(".env*\n");
        setup.write(".env", "TOKEN=first1\n");
        let (before, after) = revision_after(&setup, || setup.write(".env", "TOKEN=second\n"));
        assert_ne!(before, after);
        let (before, after) = revision_after(&setup, || setup.write(".env.local", "A=1\n"));
        assert_ne!(before, after);
    }

    #[test]
    fn the_revision_follows_an_edit_and_a_commit() {
        let setup = TestWorktree::new();
        setup.write("README.md", "# one\n");
        setup.write("new.txt", "one\n");
        let (before, after) = revision_after(&setup, || setup.write("README.md", "# two\n"));
        assert_ne!(before, after);
        let (before, after) = revision_after(&setup, || {
            setup.git(&["add", "README.md"]);
            setup.git(&["commit", "-q", "-m", "Readme"]);
        });
        assert_ne!(before, after);
    }

    #[test]
    fn the_revision_follows_files_in_a_repo_inside_the_worktree() {
        let setup = TestWorktree::new();
        setup.write("inner/src/deep.txt", "one\n");
        git_in(&setup.path().join("inner"), &["init", "-q"]);
        assert_eq!(work_in(&setup).files, ["inner/"]);
        let (before, after) = revision_after(&setup, || setup.write("inner/src/deep.txt", "two\n"));
        assert_ne!(before, after);
    }

    #[test]
    fn a_long_list_says_how_many_files_it_leaves_out() {
        let files: Vec<String> = (0..MAX_FILES + 3).map(|n| n.to_string()).collect();
        assert_eq!(more_than_shown(&files), 3);
        assert_eq!(more_than_shown(&files[..3]), 0);
    }

    #[test]
    fn a_repo_whose_folder_is_gone_cant_be_checked() {
        let setup = TestWorktree::new();
        setup.delete_the_repo();
        let gone = GoneRepo {
            repo: setup.removal.repo.clone(),
            folder: setup.removal.folder.clone(),
        };
        assert_eq!(loss(&setup), Loss::Unchecked(gone));
        fs::remove_dir_all(setup.path()).unwrap();
        assert_eq!(loss(&setup), Loss::Nothing);
    }

    #[test]
    fn a_repo_that_is_there_is_never_gone() {
        let broken = TestWorktree::new();
        fs::remove_dir_all(broken.repo.path().join(".git")).unwrap();
        assert!(of(&broken.takods_git(), &broken.removal).is_err());

        let locked = TestWorktree::new();
        set_mode(locked.repo.path(), 0o000);
        let read = of(&locked.takods_git(), &locked.removal);
        set_mode(locked.repo.path(), 0o755);
        assert!(read.is_err());
    }

    #[test]
    fn a_missing_folder_isnt_gone_while_git_can_read_the_worktree() {
        let mut setup = TestWorktree::new();
        setup.write("notes.txt", "mine\n");
        setup.removal.folder = setup.home.path().join("no-such-folder");
        assert_eq!(work_in(&setup).files, ["notes.txt"]);
    }

    #[test]
    fn a_pointer_an_arm_broke_isnt_a_gone_repo() {
        let setup = TestWorktree::new();
        setup.write(".git", "gitdir: /no/such/repo/.git/worktrees/fake-1\n");
        assert_eq!(loss(&setup), Loss::Nothing);
        setup.write("notes.txt", "mine\n");
        assert_eq!(work_in(&setup).files, ["notes.txt"]);
    }
}
