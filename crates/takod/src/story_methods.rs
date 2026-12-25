use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::story::DiffStory;
use tako_protocol::types::SessionId;

use crate::daemon::Daemon;
use crate::params::field;
use crate::worktree_methods::git_failed_in;
use crate::worktrees::{live, stories};

pub async fn get(daemon: Arc<Daemon>, params: Option<Value>) -> Result<DiffStory, RpcError> {
    let session: SessionId = field(params.as_ref(), "session")?;
    let file = daemon.session_file(&session)?;
    let targets = live::everything_shown(&file);
    let reads = targets.iter().map(async |target| {
        live::read_if_not_followed(&daemon, target)
            .await
            .map_err(|error| git_failed_in(&daemon, &target.repo, &error))
    });
    futures::future::try_join_all(reads).await?;
    stories::story_of(&daemon, &file).ok_or_else(|| RpcError::not_found("session", &session.0))
}
