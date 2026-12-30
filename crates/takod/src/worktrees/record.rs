use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::place::{GIT_POINTER, is_missing, refused};
use super::remove::Removal;
use crate::daemon::Daemon;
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
    of_worktree(git, &removal.folder, &removal.worktree)
}

pub fn keep(git: &Git, folder: &Path, worktree: &Path) -> Result<(), GitError> {
    let Some(git_folders) = git.git_folders() else {
        return Ok(());
    };
    let record = of_worktree(git, folder, worktree)?
        .ok_or_else(|| refused(worktree, "isn't a worktree of its repo"))?;
    git_folders
        .keep(worktree, &record.folder)
        .map_err(GitError::Files)
}

pub async fn keep_missing(daemon: &Daemon) {
    let git = daemon.git_without_your_path().clone();
    let worktrees = daemon.worktrees_and_their_repos();
    let kept = tokio::task::spawn_blocking(move || {
        for (worktree, folder) in worktrees {
            keep_if_missing(&git, &folder, &worktree);
        }
    });
    if let Err(error) = kept.await {
        tracing::warn!(%error, "can't look for worktrees with no kept git folder");
    }
}

fn keep_if_missing(git: &Git, folder: &Path, worktree: &Path) {
    let is_kept = git.git_folders().is_none_or(|kept| kept.has(worktree));
    if is_kept || !worktree.join(GIT_POINTER).exists() {
        return;
    }
    if let Err(error) = keep(git, folder, worktree) {
        tracing::warn!(worktree = %worktree.display(), %error, "can't keep the git folder of a worktree");
    }
}

fn of_worktree(git: &Git, folder: &Path, worktree: &Path) -> Result<Option<Record>, GitError> {
    if is_missing(folder) {
        return Ok(None);
    }
    let Some(repo) = git
        .read_lines(folder, &COMMON_DIR)?
        .and_then(|lines| lines.into_iter().next())
    else {
        return Ok(None);
    };
    find(&Path::new(&repo).join(super::WORKTREES), worktree).map_err(GitError::Files)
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
