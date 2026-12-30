use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::{GitFailedData, WorktreeWatchResult};

use crate::clients::ConnectionId;
use crate::daemon::Daemon;
use crate::git::GitError;
use crate::params::field;
use crate::worktrees::live;

pub async fn watch(
    daemon: Arc<Daemon>,
    connection: ConnectionId,
    params: Option<Value>,
) -> Result<WorktreeWatchResult, RpcError> {
    let session: Option<SessionId> = field(params.as_ref(), "session")?;
    let Some(session) = session else {
        daemon.worktrees().stop_viewing(connection);
        return Ok(WorktreeWatchResult::default());
    };
    let file = daemon.session_file(&session)?;
    daemon.worktrees().view(connection, &session);
    let targets = live::everything_shown(&file);
    let reads = targets.iter().map(async |target| {
        live::read(&daemon, target, Some(connection))
            .await
            .map(|read| read.worktree)
            .map_err(|error| git_failed_in(&daemon, &target.repo, &error))
    });
    let worktrees = futures::future::try_join_all(reads).await?;
    Ok(WorktreeWatchResult { worktrees })
}

pub fn git_failed(daemon: &Daemon, error: GitError) -> RpcError {
    RpcError::git_failed(git_failure(daemon, &error))
}

pub fn git_failed_in(daemon: &Daemon, repo: &RepoId, error: &GitError) -> RpcError {
    RpcError::git_failed(git_failure_in(daemon, repo, error))
}

pub fn git_failure_in(daemon: &Daemon, repo: &RepoId, error: &GitError) -> GitFailedData {
    GitFailedData {
        repo: Some(repo.clone()),
        ..git_failure(daemon, error)
    }
}

fn git_failure(daemon: &Daemon, error: &GitError) -> GitFailedData {
    let known_values = daemon.secret_values();
    let (command, exit) = match error {
        GitError::Failed { command, exit, .. } => (Some(command.as_str()), *exit),
        GitError::TooSlow { command, .. } => (Some(command.as_str()), None),
        GitError::Io(_) => (Some("git"), None),
        GitError::Files(_) | GitError::Refused(_) => (None, None),
    };
    GitFailedData {
        command: command.map(|command| tako_redact::redact(command, &known_values)),
        exit,
        output: tako_redact::redact(&error.to_string(), &known_values),
        repo: None,
    }
}
