use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::daemon::Daemon;
use crate::git::hooks::Hooks;
use crate::git::{CHECKOUT_LIMIT, Git, GitError};
use crate::worktrees::{WORKTREES, make_folder};

const HEARTBEATS: &str = "heartbeats";
const FOLDER: &str = "folder";
const TEMP: &str = "temp";
const MADE: &str = "made.json";

#[derive(Debug, Clone)]
pub struct Places {
    own: PathBuf,
    folder: PathBuf,
    temp: PathBuf,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Made {
    repo: PathBuf,
    commit: String,
}

impl Places {
    pub fn of(daemon: &Daemon, key: &str) -> Places {
        Places::in_folder(all(&daemon.config().home).join(folder_name(key)))
    }

    fn in_folder(own: PathBuf) -> Places {
        Places {
            folder: own.join(FOLDER),
            temp: own.join(TEMP),
            own,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn temp(&self) -> &Path {
        &self.temp
    }

    pub async fn make_ready(&self, daemon: &Daemon, repo: Option<PathBuf>) -> Result<(), String> {
        let git = daemon.git().await;
        let places = self.clone();
        let made = tokio::task::spawn_blocking(move || match repo {
            Some(repo) => places.hold_the_newest_commit_of(&git, repo),
            None => places.hold_nothing(&git),
        });
        let made = made.await.map_err(|error| error.to_string())?;
        made.map_err(|error| format!("tako can't make the folder of its command: {error}"))
    }

    fn hold_nothing(&self, git: &Git) -> Result<(), GitError> {
        if self.made().is_some() {
            self.remove(git)?;
        }
        make_folder(&self.folder)
    }

    fn hold_the_newest_commit_of(&self, git: &Git, repo: PathBuf) -> Result<(), GitError> {
        let commit = git.read_line(&repo, &["rev-parse", "HEAD"])?;
        let wanted = Made { repo, commit };
        if self.made().as_ref() == Some(&wanted) && self.folder.is_dir() {
            return Ok(());
        }
        self.remove(git)?;
        make_folder(&self.own)?;
        let path = self.folder.to_string_lossy();
        let add = [
            "worktree",
            "add",
            "--detach",
            "--lock",
            &path,
            &wanted.commit,
        ];
        self.note(&wanted).map_err(GitError::Files)?;
        git.with_hooks(Hooks::Off, &wanted.repo)?
            .write(&wanted.repo, &add, CHECKOUT_LIMIT)
    }

    fn note(&self, made: &Made) -> io::Result<()> {
        fs::write(self.own.join(MADE), serde_json::to_vec(made)?)
    }

    fn made(&self) -> Option<Made> {
        serde_json::from_slice(&fs::read(self.own.join(MADE)).ok()?).ok()
    }

    fn remove(&self, git: &Git) -> Result<(), GitError> {
        if let Some(made) = self.made().filter(|_| self.folder.exists()) {
            let path = self.folder.to_string_lossy();
            let remove = ["worktree", "remove", "--force", "--force", &path];
            let removed = git
                .with_hooks(Hooks::Off, &made.repo)
                .and_then(|git| git.write(&made.repo, &remove, CHECKOUT_LIMIT));
            if let Err(error) = removed {
                tracing::warn!(%error, "git can't remove the worktree of a heartbeat");
            }
        }
        match fs::remove_dir_all(&self.own) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(GitError::Files(error)),
            _ => Ok(()),
        }
    }
}

pub async fn remove_those_of_no_bot(daemon: &Arc<Daemon>, keys: HashSet<String>) {
    let all = all(&daemon.config().home);
    let kept: HashSet<String> = keys.iter().map(|key| folder_name(key)).collect();
    let left = tokio::task::spawn_blocking(move || left_over(&all, &kept)).await;
    let left = left.unwrap_or_default();
    if left.is_empty() {
        return;
    }
    let git = daemon.git().await;
    let removed = tokio::task::spawn_blocking(move || {
        for places in left {
            if let Err(error) = places.remove(&git) {
                tracing::warn!(%error, "can't remove the folder of a heartbeat");
            }
        }
    });
    let _ = removed.await;
}

fn left_over(all: &Path, kept: &HashSet<String>) -> Vec<Places> {
    let Ok(folders) = fs::read_dir(all) else {
        return Vec::new();
    };
    folders
        .flatten()
        .filter(|folder| !kept.contains(&*folder.file_name().to_string_lossy()))
        .map(|folder| Places::in_folder(folder.path()))
        .collect()
}

fn all(home: &Path) -> PathBuf {
    home.join(WORKTREES).join(HEARTBEATS)
}

fn folder_name(key: &str) -> String {
    key.replace('/', "+")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};

    fn worktrees(repo: &TestRepo) -> usize {
        repo.git(&["worktree", "list"]).lines().count()
    }

    #[test]
    fn the_folder_follows_the_newest_commit_and_goes_with_its_bot() {
        let home = tempfile::tempdir().unwrap();
        let (git, repo) = (test_repo::git(), TestRepo::with_your_name());
        let all = all(home.path());
        let places = Places::in_folder(all.join(folder_name("github.com/acme/api/deploys")));
        let hold = || places.hold_the_newest_commit_of(&git, repo.path().to_path_buf());
        hold().unwrap();
        fs::write(places.folder().join("state.txt"), "1").unwrap();
        hold().unwrap();
        assert!(places.folder().join("state.txt").exists());
        repo.write("status.sh", "echo ok\n");
        repo.commit("Add a status");
        hold().unwrap();
        assert!(places.folder().join("status.sh").exists());
        assert_eq!(worktrees(&repo), 2);

        let kept = HashSet::from([folder_name("github.com/acme/api/deploys")]);
        assert!(left_over(&all, &kept).is_empty());
        let left = left_over(&all, &HashSet::new());
        assert_eq!(left.len(), 1);
        left[0].remove(&git).unwrap();
        assert_eq!(worktrees(&repo), 1);
        assert!(!places.own.exists());
    }

    #[test]
    fn a_bot_with_no_repo_has_an_empty_folder() {
        let home = tempfile::tempdir().unwrap();
        let (git, repo) = (test_repo::git(), TestRepo::with_your_name());
        let places = Places::in_folder(all(home.path()).join("deploys"));
        places
            .hold_the_newest_commit_of(&git, repo.path().to_path_buf())
            .unwrap();
        places.hold_nothing(&git).unwrap();
        assert_eq!(fs::read_dir(places.folder()).unwrap().count(), 0);
        assert_eq!(worktrees(&repo), 1);
    }
}
