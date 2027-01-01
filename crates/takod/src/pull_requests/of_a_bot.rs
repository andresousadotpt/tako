use std::path::Path;
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::pull_request::{
    CantOpenData, CantOpenReason, FailedStep, LfsServer, PossibleSecret, PullRequestOpenParams,
};
use tako_protocol::types::SessionId;

use super::{draft, open, send};
use crate::bots::record::PullRequestText;
use crate::daemon::Daemon;

const NOTHING_CHANGED: &str = "The bot changed nothing, so there was nothing to open.";
const USES_LFS: &str = "The changes have Git LFS files for another server than your git host. Open the pull request yourself.";
const TOO_LATE: &str = "tako was already opening one.";

pub async fn open(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    worktree: &Path,
    text: &PullRequestText,
) -> Result<String, String> {
    let store = daemon.pull_requests();
    store.change(session, |saved| {
        saved.summary.clone_from(&text.text);
        saved.repo_mut(worktree).title = Some(text.title.clone());
    });
    let read = draft::read(daemon, session).await.map_err(said)?;
    if read
        .repos
        .iter()
        .any(|repo| repo.row.lfs_server != LfsServer::None)
    {
        return Err(USES_LFS.to_string());
    }
    let params = PullRequestOpenParams {
        session: session.clone(),
        revision: read.state.draft.revision,
        passed_secrets: Vec::new(),
    };
    let started = open::start(daemon, params).await.map_err(said)?;
    let (sending, repos) = started.ok_or_else(|| TOO_LATE.to_string())?;
    send::send(Arc::clone(daemon), sending, repos).await;
    let saved = store.saved(session);
    let repo = saved.repo(worktree).ok_or(NOTHING_CHANGED)?;
    match (&repo.failed, &repo.pull_request) {
        (Some(failed), _) => Err(why_it_failed(failed)),
        (None, Some(opened)) => Ok(opened.url.clone()),
        (None, None) => Err(NOTHING_CHANGED.to_string()),
    }
}

fn said(error: RpcError) -> String {
    let data = error.data.clone();
    let data = data.and_then(|data| serde_json::from_value::<CantOpenData>(data).ok());
    match data {
        Some(data) if data.reason == CantOpenReason::NoRepo => NOTHING_CHANGED.to_string(),
        Some(data) if data.reason == CantOpenReason::Secret => a_secret(&data.secrets),
        _ => error.message,
    }
}

fn why_it_failed(failed: &FailedStep) -> String {
    if failed.secrets.is_empty() {
        failed.output.clone()
    } else {
        a_secret(&failed.secrets)
    }
}

fn a_secret(secrets: &[PossibleSecret]) -> String {
    match secrets.first() {
        Some(secret) => format!(
            "The changes may have a secret, in {} at line {}. Look at it before you push.",
            secret.path, secret.line
        ),
        None => "The changes may have a secret.".to_string(),
    }
}
