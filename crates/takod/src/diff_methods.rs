use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::diff::FileDiff;

use crate::daemon::Daemon;
use crate::diff::cache::Key;
use crate::git::GitError;
use crate::params::field;
use crate::worktree_methods::git_failed;
use crate::worktrees::file_diff;
use crate::worktrees::live::{self, Target};

pub async fn get(daemon: Arc<Daemon>, params: Option<Value>) -> Result<FileDiff, RpcError> {
    let worktree: PathBuf = field(params.as_ref(), "worktree")?;
    let path: String = field(params.as_ref(), "path")?;
    let target = live::target_of_worktree(&daemon, &worktree)
        .ok_or_else(|| RpcError::not_found("worktree", &worktree.to_string_lossy()))?;
    of_file(&daemon, target, path).await
}

pub async fn of_file(
    daemon: &Arc<Daemon>,
    target: Target,
    path: String,
) -> Result<FileDiff, RpcError> {
    let file = live::changed_file(daemon, &target, &path)
        .await
        .map_err(|error| git_failed(daemon, error))?
        .ok_or_else(|| RpcError::not_found("changed file", &path))?;
    let key = Key {
        worktree: target.worktree.clone(),
        path,
        revision: file.revision,
    };
    let diff = match daemon.diffs().get(&key) {
        Some(diff) => diff,
        None => {
            let git = daemon.git().await;
            let read = move || {
                let folder = target.text_folder();
                file_diff::read(&git, folder, &target.base, target.new_side(), &file.change)
            };
            let diff = tokio::task::spawn_blocking(read)
                .await
                .unwrap_or_else(|error| Err(GitError::Io(error.into())))
                .map_err(|error| git_failed(daemon, error))?;
            daemon.diffs().keep(key, diff.clone());
            diff
        }
    };
    Ok(FileDiff {
        revision: file.worktree_revision,
        ..diff
    })
}
