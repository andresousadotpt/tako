use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::pull_request::{FailedStep, OpenedPullRequest, SendStep};
use tako_protocol::types::SessionId;

use super::draft;
use super::file::SavedRepo;
use super::links::Links;
use super::send;
use crate::daemon::Daemon;
use crate::git_host_methods::in_background;
use crate::repo_folder::RepoFolder;

struct Work(Arc<Daemon>);

impl Work {
    fn started(daemon: &Arc<Daemon>) -> Work {
        daemon.send_started();
        Work(Arc::clone(daemon))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        self.0.send_ended();
    }
}

pub fn after_a_move(daemon: &Arc<Daemon>, session: &SessionId, opened: usize) {
    if opened < 2 {
        return;
    }
    let work = Work::started(daemon);
    let session = session.clone();
    tokio::spawn(async move {
        let daemon = &work.0;
        let turn = daemon.pull_requests().turn(&session);
        let _no_push = turn.lock_owned().await;
        if let Err(error) = link_all(daemon, &session).await {
            tracing::warn!(
                message = error.message,
                "can't change the links after a move"
            );
        }
    });
}

async fn link_all(daemon: &Arc<Daemon>, session: &SessionId) -> Result<(), RpcError> {
    let state = draft::read(daemon, session).await?.state;
    let links = Links::between(&state.pull_requests, state.draft.order_reason);
    for (place, opened) in state.pull_requests.iter().enumerate() {
        let failed = link(daemon, session, opened, &links, place).await.err();
        daemon.pull_requests().change(session, |saved| {
            let repo = saved.repo_mut(&opened.worktree);
            let is_about_links = |failed: &FailedStep| failed.step == SendStep::Link;
            if failed.is_some() || repo.failed.as_ref().is_some_and(is_about_links) {
                repo.failed = failed;
            }
        });
    }
    send::tell_apps(daemon, session).await;
    Ok(())
}

pub async fn link(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    opened: &OpenedPullRequest,
    links: &Links,
    place: usize,
) -> Result<(), FailedStep> {
    let store = daemon.pull_requests();
    let worktree = opened.worktree.as_path();
    let has_old_links = |repo: &SavedRepo| !repo.left_out && repo.linked != links.urls;
    if !store
        .saved(session)
        .repo(worktree)
        .is_some_and(has_old_links)
    {
        return Ok(());
    }
    let folder = RepoFolder::of_worktree(
        Arc::clone(daemon),
        opened.repo.clone(),
        worktree.to_path_buf(),
    )
    .await;
    let (host_type, url, to_link) = (opened.host_type, opened.url.clone(), links.clone());
    let linked = in_background(move || {
        Ok(send::id_of(&url, SendStep::Link).and_then(|id| {
            let driver = folder.driver(host_type).ok_or_else(|| {
                let cli = host_type.cli().unwrap_or("the CLI");
                send::could_not(SendStep::Link, format!("tako can't find {cli}."))
            })?;
            send::link(driver.as_ref(), &id, &to_link, place)
                .map_err(|error| send::host_failed(SendStep::Link, &error))
        }))
    });
    linked
        .await
        .unwrap_or_else(|error| Err(send::could_not(SendStep::Link, error.message)))?;
    store.change(session, |saved| {
        saved.repo_mut(worktree).linked.clone_from(&links.urls);
    });
    Ok(())
}
