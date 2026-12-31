use std::cmp::Reverse;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::session::SessionRepo;
use tako_protocol::storage::{ListedRepo, RepoBranchResult, RepoId, RepoListResult};

use crate::daemon::Daemon;
use crate::params::field;
use crate::scratch;
use crate::sessions::file::SessionFile;
use crate::worktree_methods::git_failed;

const CURRENT_BRANCH: [&str; 4] = ["symbolic-ref", "--quiet", "--short", "HEAD"];

pub async fn branch(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<RepoBranchResult, RpcError> {
    let folder: PathBuf = field(params.as_ref(), "path")?;
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(RpcError::bad_folder(&folder));
    }
    if scratch::holds(&daemon.config().home, &folder) {
        return Ok(RepoBranchResult { branch: None });
    }
    let git = daemon.git().await;
    let read = tokio::task::spawn_blocking(move || git.read_lines(&folder, &CURRENT_BRANCH))
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?;
    let lines = read.map_err(|error| git_failed(&daemon, error))?;
    Ok(RepoBranchResult {
        branch: lines.and_then(|lines| lines.into_iter().next()),
    })
}

pub fn yours(daemon: &Daemon) -> Vec<ListedRepo> {
    let mut repos = daemon.list_repos().repos;
    repos.retain(|listed| !listed.repo.is_a_folder());
    repos
}

pub fn one_of_yours(daemon: &Daemon, repo: &RepoId) -> Result<ListedRepo, RpcError> {
    let mut repos = yours(daemon).into_iter();
    repos
        .find(|listed| listed.repo == *repo)
        .ok_or_else(|| RpcError::not_found("repo", &repo.0))
}

pub fn folders_newest_first(daemon: &Daemon, repo: &RepoId) -> Result<Vec<PathBuf>, RpcError> {
    let mut folders = one_of_yours(daemon, repo)?.folders;
    let last_used = daemon.list_repos().last_used;
    folders.sort_by_key(|folder| Reverse(last_used.get(folder).copied()));
    Ok(folders)
}

pub fn newest_folder(daemon: &Daemon, repo: &RepoId) -> Option<PathBuf> {
    newest_folder_in(&daemon.list_repos(), repo)
}

pub fn newest_folder_in(listed: &RepoListResult, repo: &RepoId) -> Option<PathBuf> {
    let own = listed.repos.iter().find(|own| own.repo == *repo)?;
    let folders = own.folders.iter().filter(|folder| folder.is_dir());
    let newest = folders.max_by_key(|folder| listed.last_used.get(*folder).copied());
    newest.cloned()
}

pub fn list(home: &Path, newest_first: &[SessionFile]) -> Vec<ListedRepo> {
    let mut listed_folders = HashSet::new();
    let mut repos: Vec<ListedRepo> = Vec::new();
    for entry in newest_first.iter().flat_map(|file| your_repos(home, file)) {
        if !listed_folders.insert(&entry.folder) {
            continue;
        }
        match repos.iter_mut().find(|listed| listed.repo == entry.repo) {
            Some(listed) => listed.folders.push(entry.folder.clone()),
            None => repos.push(ListedRepo {
                repo: entry.repo.clone(),
                folders: vec![entry.folder.clone()],
            }),
        }
    }
    repos
}

fn your_repos<'a>(home: &Path, file: &'a SessionFile) -> impl Iterator<Item = &'a SessionRepo> {
    let scratch = scratch::own_folder(home, file);
    current_repos(file).filter(move |entry| Some(&entry.folder) != scratch.as_ref())
}

fn current_repos(file: &SessionFile) -> impl Iterator<Item = &SessionRepo> {
    file.repos.iter().enumerate().filter_map(|(index, entry)| {
        let mut later = file.repos[index + 1..].iter();
        let is_current = later.all(|other| other.folder != entry.folder);
        is_current.then_some(entry)
    })
}

#[cfg(test)]
mod tests {
    use tako_protocol::agent::PermissionMode;
    use tako_protocol::types::SessionId;

    use super::*;

    const HOME: &str = "/Users/example/.tako";

    fn session(repos: &[(&str, &str)]) -> SessionFile {
        let folders = repos.iter().map(|(folder, _)| PathBuf::from(folder));
        let mut file = SessionFile::new(
            SessionId("api".to_string()),
            PermissionMode::AcceptEdits,
            folders.collect(),
        );
        let identified: Vec<_> = repos
            .iter()
            .map(|(folder, repo)| (PathBuf::from(folder), Some(RepoId(repo.to_string()))))
            .collect();
        file.add_repos(&identified);
        file
    }

    fn listed(files: &[SessionFile]) -> Vec<(String, Vec<PathBuf>)> {
        list(Path::new(HOME), files)
            .into_iter()
            .map(|listed| (listed.repo.0, listed.folders))
            .collect()
    }

    fn row(repo: &str, folders: &[&str]) -> (String, Vec<PathBuf>) {
        (
            repo.to_string(),
            folders.iter().map(PathBuf::from).collect(),
        )
    }

    #[test]
    fn the_newest_session_comes_first() {
        let files = [
            session(&[("/work/api", "acme/api")]),
            session(&[("/repos/web", "acme/web"), ("/repos/api", "acme/api")]),
            session(&[("/work/api", "acme/api")]),
        ];
        assert_eq!(
            listed(&files),
            [
                row("acme/api", &["/work/api", "/repos/api"]),
                row("acme/web", &["/repos/web"]),
            ]
        );
    }

    #[test]
    fn a_folder_shows_only_under_its_newest_repo_id() {
        let changed = session(&[
            ("/repos/api", "local/9f2c"),
            ("/repos/api", "github.com/acme/api"),
        ]);
        let old = session(&[("/repos/api", "local/9f2c")]);
        assert_eq!(
            listed(&[changed, old]),
            [row("github.com/acme/api", &["/repos/api"])]
        );
    }

    #[test]
    fn no_sessions_give_no_repos() {
        assert!(listed(&[]).is_empty());
    }

    #[test]
    fn a_scratch_folder_isnt_one_of_your_repos() {
        let mut file = session(&[
            ("/Users/example/.tako/scratch/api", "folder/9f2c"),
            ("/repos/web", "acme/web"),
        ]);
        file.has_scratch_folder = true;
        assert_eq!(listed(&[file]), [row("acme/web", &["/repos/web"])]);
    }
}
