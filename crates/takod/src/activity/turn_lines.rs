use std::path::{Path, PathBuf};

use tako_protocol::activity::LinesChanged;
use tako_protocol::storage::RepoId;

use crate::git::changes::{self, Change};
use crate::git::hooks::Hooks;
use crate::git::{Git, GitError, staging};

const GO_ON_AFTER_AN_ERROR: [&str; 1] = ["--ignore-errors"];
const OBJECTS: [&str; 4] = [
    "rev-parse",
    "--path-format=absolute",
    "--git-path",
    "objects",
];

pub struct WorktreeAtStart {
    git: Git,
    worktree: PathBuf,
    tree: String,
    _own_objects: tempfile::TempDir,
}

impl WorktreeAtStart {
    pub fn read(git: &Git, worktree: &Path) -> Result<WorktreeAtStart, GitError> {
        let own = tempfile::tempdir().map_err(GitError::Files)?;
        let git = with_own_objects(git, worktree, own.path())?;
        let tree = tree_of(&git, worktree)?;
        Ok(WorktreeAtStart {
            git,
            worktree: worktree.to_path_buf(),
            tree,
            _own_objects: own,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.worktree
    }

    pub fn changes_since(&self) -> Result<Vec<Change>, GitError> {
        let now = tree_of(&self.git, &self.worktree)?;
        if now == self.tree {
            return Ok(Vec::new());
        }
        changes::between(&self.git, &self.worktree, &self.tree, &now)
    }
}

pub fn with_own_objects(git: &Git, worktree: &Path, own: &Path) -> Result<Git, GitError> {
    let theirs = git.read_line(worktree, &OBJECTS)?;
    let git = git.with_hooks(Hooks::Off, worktree)?;
    Ok(git.with_objects(own, Path::new(&theirs)))
}

pub fn tree_of(git: &Git, worktree: &Path) -> Result<String, GitError> {
    let index = changes::index_with(git, worktree, &[])?;
    let git = git.clone().with_index(index.path());
    for step in staging::of_everything(&git, worktree, &GO_ON_AFTER_AN_ERROR)? {
        git.read_input(worktree, &step.args, step.input)?;
    }
    git.read_line(worktree, &["write-tree"])
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TurnLines {
    repos: Vec<RepoId>,
    files: Vec<String>,
    added: u32,
    removed: u32,
}

impl TurnLines {
    pub fn add(&mut self, repo: Option<RepoId>, changes: Vec<Change>) {
        if changes.is_empty() {
            return;
        }
        self.repos.extend(repo);
        for change in changes {
            self.added = self.added.saturating_add(change.added);
            self.removed = self.removed.saturating_add(change.removed);
            self.files.push(change.path);
        }
    }

    pub fn repos(&self) -> &[RepoId] {
        &self.repos
    }

    pub fn shown(&self, known_values: &[String]) -> Option<LinesChanged> {
        let only_file = match self.files.as_slice() {
            [] => return None,
            [file] => Some(tako_redact::redact(file, known_values)),
            _ => None,
        };
        Some(LinesChanged {
            files: u32::try_from(self.files.len()).unwrap_or(u32::MAX),
            only_file,
            added: self.added,
            removed: self.removed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worktrees::test_worktree::TestWorktree;

    fn start_of(test: &TestWorktree) -> WorktreeAtStart {
        WorktreeAtStart::read(&test.takods_git(), test.path()).unwrap()
    }

    fn lines_since(start: &WorktreeAtStart) -> Option<LinesChanged> {
        let mut lines = TurnLines::default();
        lines.add(None, start.changes_since().unwrap());
        lines.shown(&[])
    }

    #[test]
    fn a_turn_counts_only_its_own_lines() {
        let test = TestWorktree::new();
        test.write("client.rs", "one\ntwo\n");
        test.write("notes.md", "from an earlier turn\n");
        let start = start_of(&test);
        assert_eq!(lines_since(&start), None);
        test.write("client.rs", "one\n2\nthree\n");
        assert_eq!(
            lines_since(&start),
            Some(LinesChanged {
                files: 1,
                only_file: Some("client.rs".to_string()),
                added: 2,
                removed: 1,
            })
        );
    }

    #[test]
    fn a_commit_in_the_turn_changes_nothing_in_the_count() {
        let test = TestWorktree::new();
        let start = start_of(&test);
        test.write("a.rs", "a\n");
        test.write("b.rs", "b\n");
        test.commit("Add two files");
        let lines = lines_since(&start).unwrap();
        assert_eq!((lines.files, lines.only_file), (2, None));
        assert_eq!((lines.added, lines.removed), (2, 0));
    }

    #[test]
    fn the_repo_gets_no_copy_of_a_new_file() {
        let test = TestWorktree::new();
        test.write("scratch.txt", "only here\n");
        let _start = start_of(&test);
        let object = test.git(&["hash-object", "scratch.txt"]);
        let is_there = ["cat-file", "-e", object.trim()];
        assert!(test.takods_git().read(test.path(), &is_there).is_err());
    }
}
