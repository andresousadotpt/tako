use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::git_host::GitHostCheckResult;
use tako_protocol::types::Empty;

use crate::daemon::Daemon;
use crate::git_hosts::repo_host;
use crate::params::field;
use crate::repo_folder::RepoFolder;
use crate::repo_settings::{self, GitSettings};
use crate::storage::set_error;
use crate::worktrees::live;

pub async fn check(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<GitHostCheckResult, RpcError> {
    let repo_folder = open(daemon, params.as_ref()).await?;
    in_background(move || check_folder(&repo_folder)).await
}

pub async fn set(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let settings = GitSettings {
        host: field(params.as_ref(), "host_type")?,
        base_remote: field(params.as_ref(), "base_remote")?,
        hooks: None,
    };
    let repo_folder = open(daemon, params.as_ref()).await?;
    in_background(move || set_in_folder(&repo_folder, &settings)).await
}

pub async fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, RpcError> + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(RpcError::internal(error.to_string())))
}

async fn open(daemon: Arc<Daemon>, params: Option<&Value>) -> Result<RepoFolder, RpcError> {
    let folder: PathBuf = field(params, "folder")?;
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(RpcError::bad_folder(&folder));
    }
    Ok(match live::target_of_worktree(&daemon, &folder) {
        Some(target) => RepoFolder::of_worktree(daemon, target.repo, folder).await,
        None => RepoFolder::open(daemon, folder).await,
    })
}

fn check_folder(repo_folder: &RepoFolder) -> Result<GitHostCheckResult, RpcError> {
    let ready = repo_folder.ready_host()?;
    Ok(GitHostCheckResult {
        host: ready.repo.host,
        host_type: ready.host_type,
        project: ready.repo.path,
        base_remote: ready.base_remote,
        remotes: ready.remotes,
        cli: ready.cli.to_string(),
        account: ready.account,
        token_in_plain_text: ready.token_in_plain_text,
    })
}

fn set_in_folder(repo_folder: &RepoFolder, settings: &GitSettings) -> Result<Empty, RpcError> {
    if let Some(remote) = &settings.base_remote {
        let names = repo_host::names(&repo_folder.git, &repo_folder.folder)
            .map_err(|error| repo_folder.git_failed(error))?;
        if !names.contains(remote) {
            return Err(RpcError::invalid_params("base_remote"));
        }
    }
    let repo = repo_folder
        .repo_id()?
        .ok_or_else(|| RpcError::not_found("repo", &repo_folder.folder.to_string_lossy()))?;
    repo_settings::write_git(&repo_folder.daemon.config().home, &repo, settings)
        .map_err(|error| set_error(vec!["git".to_string()], error))?;
    Ok(Empty {})
}
