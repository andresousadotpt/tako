use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::fixed_error::Edit;
use crate::activity::turn_lines::{tree_of, with_own_objects};
use crate::copies::Copies;
use crate::git::{Git, GitError};

const MOST_FILES_READ: usize = 100;
const MOST_LINES_READ: usize = 100;
const PATHS: [&str; 4] = ["diff-tree", "-r", "-z", "--name-only"];
const PATCH: [&str; 8] = [
    "--literal-pathspecs",
    "diff-tree",
    "-r",
    "-p",
    "--unified=0",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
];

pub struct FolderTrees {
    git: Git,
    folder: PathBuf,
    copies: Option<Arc<Copies>>,
    _own_objects: tempfile::TempDir,
}

impl FolderTrees {
    pub fn of_a_worktree(git: &Git, worktree: &Path) -> Result<FolderTrees, GitError> {
        let own = tempfile::tempdir().map_err(GitError::Files)?;
        Ok(FolderTrees {
            git: with_own_objects(git, worktree, own.path())?,
            folder: worktree.to_path_buf(),
            copies: None,
            _own_objects: own,
        })
    }

    pub fn of_a_plain_folder(copies: Arc<Copies>, folder: &Path) -> Result<FolderTrees, GitError> {
        let own = tempfile::tempdir().map_err(GitError::Files)?;
        Ok(FolderTrees {
            git: copies.with_own_objects(own.path()),
            folder: folder.to_path_buf(),
            copies: Some(copies),
            _own_objects: own,
        })
    }

    pub fn until(&mut self, deadline: Instant) -> &FolderTrees {
        self.git = self.git.clone().until(deadline);
        self
    }

    pub fn now(&self) -> Result<String, GitError> {
        match &self.copies {
            Some(copies) => Ok(copies.tree_now(&self.git)?),
            None => tree_of(&self.git, &self.folder),
        }
    }

    pub fn edits(
        &self,
        from: &str,
        to: &str,
        is_shown: &dyn Fn(&Path) -> bool,
    ) -> Result<Vec<Edit>, GitError> {
        if from == to {
            return Ok(Vec::new());
        }
        let args = [&PATHS[..], &[from, to]].concat();
        let printed = self.git.read(&self.folder, &args)?;
        let paths = printed.split(|byte| *byte == 0);
        let paths = paths.filter(|path| !path.is_empty());
        let mut edits = Vec::new();
        let mut lines = 0;
        for path in paths.take(MOST_FILES_READ) {
            let path = String::from_utf8_lossy(path).into_owned();
            if lines >= MOST_LINES_READ || !is_shown(&self.folder.join(&path)) {
                continue;
            }
            let args = [&PATCH[..], &[from, to, "--", &path]].concat();
            let patch = self.git.read(&self.folder, &args)?;
            let patch = String::from_utf8_lossy(&patch);
            let (old, new) = changed_lines(&patch);
            if old.is_empty() && new.is_empty() {
                continue;
            }
            lines += old.len() + new.len();
            edits.push(Edit {
                path,
                old: old.join("\n"),
                new: new.join("\n"),
            });
        }
        Ok(edits)
    }
}

fn changed_lines(patch: &str) -> (Vec<&str>, Vec<&str>) {
    let hunks = patch.lines().skip_while(|line| !line.starts_with("@@"));
    let (mut old, mut new) = (Vec::new(), Vec::new());
    for line in hunks {
        if let Some(line) = line.strip_prefix('-') {
            old.push(line);
        } else if let Some(line) = line.strip_prefix('+') {
            new.push(line);
        }
    }
    (old, new)
}
