use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::place::{GIT_POINTER, is_missing};
use super::remove::Removal;
use crate::git::{Git, GitError};

const COMMON_DIR: [&str; 3] = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
const POINTS_BACK: &str = "gitdir";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub folder: PathBuf,
}

impl Record {
    pub fn head(&self) -> String {
        let name = self.folder.file_name().unwrap_or_default();
        format!("{}/{}/HEAD", super::WORKTREES, name.to_string_lossy())
    }
}

pub fn of(git: &Git, removal: &Removal) -> Result<Option<Record>, GitError> {
    if is_missing(&removal.folder) {
        return Ok(None);
    }
    let Some(repo) = git
        .read_lines(&removal.folder, &COMMON_DIR)?
        .and_then(|lines| lines.into_iter().next())
    else {
        return Ok(None);
    };
    find(&Path::new(&repo).join(super::WORKTREES), &removal.worktree).map_err(GitError::Files)
}

fn find(records: &Path, worktree: &Path) -> io::Result<Option<Record>> {
    let entries = match fs::read_dir(records) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        entries => entries?,
    };
    let pointer = real(&worktree.join(GIT_POINTER))?;
    for entry in entries {
        let folder = entry?.path();
        let points_back = match fs::read_to_string(folder.join(POINTS_BACK)) {
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            text => folder.join(text?.trim()),
        };
        if real(&points_back)? == pointer {
            return Ok(Some(Record { folder }));
        }
    }
    Ok(None)
}

fn real(path: &Path) -> io::Result<PathBuf> {
    match path.canonicalize() {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            match (path.parent(), path.file_name()) {
                (Some(parent), Some(name)) => Ok(real(parent)?.join(name)),
                _ => Err(error),
            }
        }
        found => found,
    }
}
