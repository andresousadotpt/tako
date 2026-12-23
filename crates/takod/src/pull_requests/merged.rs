use std::path::PathBuf;
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::pull_request::OpenedPullRequest;
use tako_protocol::types::SessionId;

use super::draft;
use super::open::to_send;
use crate::daemon::Daemon;
use crate::git_host_methods::in_background;
use crate::git_hosts::{GitHost, HostError, Polled, PullRequest, PullRequestId, PullRequestState};
use crate::repo_folder::RepoFolder;

struct Merged {
    worktree: PathBuf,
    url: String,
    commit: String,
}

pub async fn check(daemon: &Arc<Daemon>, session: &SessionId) -> Result<(), RpcError> {
    let read = draft::read(daemon, session).await?;
    let saved = daemon.pull_requests().saved(session);
    let worktrees = to_send(read.repos, &saved)
        .into_iter()
        .map(|repo| repo.target.worktree);
    look(daemon, session, worktrees).await;
    Ok(())
}

pub async fn look(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    worktrees: impl Iterator<Item = PathBuf>,
) {
    let store = daemon.pull_requests();
    let saved = store.saved(session);
    let looks = worktrees
        .filter_map(|worktree| saved.repo(&worktree)?.open_pull_request().cloned())
        .map(|opened| ask_the_host(Arc::clone(daemon), opened));
    let merged = futures::future::join_all(looks).await;
    store.change(session, |saved| {
        for merged in merged.into_iter().flatten() {
            let repo = saved.repo_mut(&merged.worktree);
            repo.remember_the_merge(&merged.url, merged.commit);
        }
    });
}

async fn ask_the_host(daemon: Arc<Daemon>, opened: OpenedPullRequest) -> Option<Merged> {
    let OpenedPullRequest {
        worktree,
        repo,
        host_type,
        url,
        ..
    } = opened;
    let folder = RepoFolder::of_worktree(daemon, repo, worktree.clone()).await;
    let id = PullRequestId::from_url(&url)?;
    let read = in_background(move || {
        let driver = folder.driver(host_type);
        Ok(driver.map(|driver| read(driver.as_ref(), &id)))
    });
    let answer = read.await.ok()??;
    let answer = answer
        .inspect_err(|error| tracing::warn!(%error, "can't tell if a pull request is merged"));
    let pull_request = answer.ok()??;
    let is_merged = pull_request.state == PullRequestState::Merged;
    is_merged.then_some(Merged {
        worktree,
        url,
        commit: pull_request.commit,
    })
}

pub fn read(driver: &dyn GitHost, id: &PullRequestId) -> Result<Option<PullRequest>, HostError> {
    Ok(match driver.read(id, None)? {
        Polled::Read { pull_request, .. } => Some(*pull_request),
        Polled::NotModified => None,
    })
}
