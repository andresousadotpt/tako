use std::path::PathBuf;
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::pull_request::{OpenedPullRequest, PullRequestEnd};
use tako_protocol::types::SessionId;

use super::draft;
use super::file::Ended;
use super::open::to_send;
use crate::daemon::Daemon;
use crate::git_host_methods::in_background;
use crate::git_hosts::{GitHost, HostError, Polled, PullRequest, PullRequestId, PullRequestState};
use crate::repo_folder::RepoFolder;

struct Answer {
    worktree: PathBuf,
    url: String,
    ended: Option<Ended>,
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
        .filter_map(|worktree| {
            saved
                .repo(&worktree)?
                .pull_request_that_can_change()
                .cloned()
        })
        .map(|opened| ask_the_host(Arc::clone(daemon), opened));
    let answers = futures::future::join_all(looks).await;
    store.change(session, |saved| {
        for answer in answers.into_iter().flatten() {
            let repo = saved.repo_mut(&answer.worktree);
            repo.remember_the_answer(&answer.url, answer.ended);
        }
    });
}

async fn ask_the_host(daemon: Arc<Daemon>, opened: OpenedPullRequest) -> Option<Answer> {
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
        .inspect_err(|error| tracing::warn!(%error, "can't tell if a pull request is still open"));
    let pull_request = answer.ok()??;
    let how = match pull_request.state {
        PullRequestState::Open => None,
        PullRequestState::Merged => Some(PullRequestEnd::Merged),
        PullRequestState::Closed => Some(PullRequestEnd::Closed),
    };
    Some(Answer {
        worktree,
        url,
        ended: how.map(|how| Ended {
            how,
            last_commit: pull_request.commit,
        }),
    })
}

pub fn read(driver: &dyn GitHost, id: &PullRequestId) -> Result<Option<PullRequest>, HostError> {
    Ok(match driver.read(id, None)? {
        Polled::Read { pull_request, .. } => Some(*pull_request),
        Polled::NotModified => None,
    })
}
