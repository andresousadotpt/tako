use std::sync::Arc;
use std::time::Duration;

use tako_protocol::RpcError;
use tako_protocol::git_host::{HostNotReadyData, NotReadyReason};
use tako_protocol::pull_request::{
    CantOpenData, CantOpenReason, PossibleSecret, PullRequestOpenParams, PullRequests,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tokio::sync::OwnedMutexGuard;

use super::draft::{self, RepoRead};
use super::ended;
use super::file::{Saved, SavedRepo};
use super::scan::{Scan, keep_the_first};
use super::send::{self, RepoToSend, Sending};
use super::store::PullRequestStore;
use crate::daemon::Daemon;
use crate::git::hooks::Hooks;
use crate::git_host_methods::in_background;
use crate::git_hosts::HeadBranch;
use crate::git_hosts::repo_host::PushTo;
use crate::repo_folder::RepoFolder;

const LOOK_AGAIN: Duration = Duration::from_millis(50);

pub async fn open(
    daemon: Arc<Daemon>,
    params: PullRequestOpenParams,
) -> Result<PullRequests, RpcError> {
    let session = params.session.clone();
    let Some((sending, repos)) = start(&daemon, params).await? else {
        return Ok(daemon.pull_requests().last_told(&session));
    };
    let state = send::tell_apps(&daemon, &session).await;
    tokio::spawn(send::send(daemon, sending, repos));
    Ok(state)
}

pub async fn start(
    daemon: &Arc<Daemon>,
    params: PullRequestOpenParams,
) -> Result<Option<(Sending, Vec<Arc<RepoToSend>>)>, RpcError> {
    let session = params.session;
    daemon.refuse_new_work()?;
    daemon.session_file(&session)?;
    let store = daemon.pull_requests();
    let Some(turn) = turn_to_send(store, &session).await else {
        return Ok(None);
    };
    let read = draft::read(daemon, &session).await?;
    let revision = read.state.draft.revision;
    if revision != params.revision {
        return Err(refused(CantOpenReason::Revision, None));
    }
    let saved = store.saved(&session);
    let to_send = to_send(read.repos, &saved);
    refuse_an_unfinished_draft(daemon, &read.state, &to_send, &saved)?;
    let ready = futures::future::try_join_all(
        to_send
            .into_iter()
            .map(|repo| ready_to_send(Arc::clone(daemon), &saved, repo)),
    )
    .await?;
    store.pass_secrets(&session, params.passed_secrets);
    refuse_secrets(daemon, &session, &ready).await?;
    let worktrees = ready.iter().map(|repo| repo.target.worktree.clone());
    ended::look(daemon, &session, worktrees).await;
    let read_again = draft::read(daemon, &session).await?;
    if read_again.state.draft.revision != revision {
        return Err(refused(CantOpenReason::Revision, None));
    }
    refuse_an_arm_in_a_turn(daemon, &session)?;
    daemon.refuse_new_work()?;
    let sending = send::start(daemon, &session, turn, &ready);
    Ok(Some((sending, ready)))
}

async fn turn_to_send(
    store: &PullRequestStore,
    session: &SessionId,
) -> Option<OwnedMutexGuard<()>> {
    loop {
        if store.is_sending(session) {
            return None;
        }
        let turn = store.turn(session).lock_owned();
        if let Ok(turn) = tokio::time::timeout(LOOK_AGAIN, turn).await {
            return Some(turn);
        }
    }
}

pub fn refused(reason: CantOpenReason, repo: Option<RepoId>) -> RpcError {
    RpcError::cant_open(CantOpenData {
        repo,
        ..CantOpenData::because(reason)
    })
}

pub fn to_send(repos: Vec<RepoRead>, saved: &Saved) -> Vec<RepoRead> {
    let mut included = repos;
    included.retain(|repo| repo.row.included && !repo.row.has_ended_with_nothing_new());
    let opens_one = |repo: &RepoRead| !saved.has_a_pull_request(&repo.target.worktree);
    let is_a_first_push = |repo: &RepoRead| opens_one(repo) && !repo.row.added_later;
    if included.iter().any(is_a_first_push) {
        return included;
    }
    let is_unfinished = included.iter().any(|repo| repo.row.failed.is_some());
    let was_in_the_last_run = |repo: &RepoRead| {
        let mut last_run = saved.progress.iter();
        last_run.any(|progress| progress.worktree == repo.target.worktree)
    };
    included.retain(|repo| {
        opens_one(repo)
            || repo.row.has_new_work()
            || repo.row.failed.is_some()
            || (is_unfinished && was_in_the_last_run(repo))
    });
    included
}

fn refuse_an_unfinished_draft(
    daemon: &Daemon,
    state: &PullRequests,
    to_send: &[RepoRead],
    saved: &Saved,
) -> Result<(), RpcError> {
    if to_send.is_empty() {
        return Err(refused(CantOpenReason::NoRepo, None));
    }
    let has_one = |repo: &&RepoRead| saved.has_a_pull_request(&repo.target.worktree);
    if state.draft.has_no_summary() && !to_send.iter().all(|repo| has_one(&repo)) {
        return Err(refused(CantOpenReason::NoSummary, None));
    }
    let mut with_one = to_send.iter().filter(has_one);
    if let Some(repo) = with_one.find(|repo| repo.row.needs_a_commit_message()) {
        let id = Some(repo.target.repo.clone());
        return Err(refused(CantOpenReason::NoCommitMessage, id));
    }
    refuse_an_arm_in_a_turn(daemon, &state.session)?;
    let elsewhere = to_send.iter().find(|repo| repo.row.on_other_branch);
    if let Some(repo) = elsewhere {
        let id = Some(repo.target.repo.clone());
        return Err(refused(CantOpenReason::OtherBranch, id));
    }
    match to_send.iter().find(|repo| repo.row.several_push_urls) {
        Some(repo) => {
            let id = Some(repo.target.repo.clone());
            Err(refused(CantOpenReason::SeveralPushUrls, id))
        }
        None => Ok(()),
    }
}

pub fn refuse_an_arm_in_a_turn(daemon: &Daemon, session: &SessionId) -> Result<(), RpcError> {
    let working = daemon.arms().working();
    let of_the_session = daemon.arms().of_session(session);
    if of_the_session.iter().any(|arm| working.contains(arm)) {
        return Err(refused(CantOpenReason::ArmInTurn, None));
    }
    Ok(())
}

async fn ready_to_send(
    daemon: Arc<Daemon>,
    saved: &Saved,
    read: RepoRead,
) -> Result<Arc<RepoToSend>, RpcError> {
    let RepoRead { target, row, facts } = read;
    let goes_into = saved
        .repo(&target.worktree)
        .and_then(SavedRepo::open_pull_request)
        .cloned();
    let title = if row.ended.is_some() && !row.files_to_commit.is_empty() {
        draft::first_line(&row.commit_message)
    } else {
        row.title
    };
    let commit_message = if saved.has_a_pull_request(&target.worktree) {
        row.commit_message
    } else {
        title.clone()
    };
    let by_a_bot = daemon.is_a_bots(&target.session);
    let folder =
        RepoFolder::of_worktree(daemon, target.repo.clone(), target.worktree.clone()).await;
    in_background(move || {
        let host = folder.ready_host()?;
        let (PushTo::One(push_to), Some(base)) = (facts.push_to, row.base) else {
            return Err(RpcError::host_not_ready(HostNotReadyData {
                reason: NotReadyReason::NoRemote,
                repo: Some(target.repo),
                host: Some(host.repo.host),
                host_type: Some(host.host_type),
                base_remote: Some(host.base_remote),
                remotes: host.remotes,
                output: None,
            }));
        };
        Ok(Arc::new(RepoToSend {
            git: folder.git,
            title,
            commit_message,
            goes_into,
            follows_an_ended_one: row.ended.is_some(),
            worktree_revision: row.worktree_revision,
            hooks: if by_a_bot { Hooks::Off } else { facts.hooks },
            head_before: facts.head,
            head: HeadBranch {
                repo: push_to.repo.clone(),
                branch: target.branch.clone(),
            },
            push_to,
            lfs_server: facts.lfs_server,
            base,
            host_type: host.host_type,
            base_repo: host.repo,
            draft: by_a_bot,
            driver: host.driver,
            target,
        }))
    })
    .await
}

async fn refuse_secrets(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    repos: &[Arc<RepoToSend>],
) -> Result<(), RpcError> {
    let key = daemon
        .pull_requests()
        .id_key()
        .map_err(|error| RpcError::internal(error.to_string()))?;
    let mut found: Vec<PossibleSecret> = Vec::new();
    for repo in repos {
        let (daemon, repo) = (Arc::clone(daemon), Arc::clone(repo));
        let secrets = in_background(move || {
            let scan = Scan {
                git: &repo.git,
                worktree: &repo.target.worktree,
                repo: &repo.target.repo,
                known_values: &daemon.secret_values(),
                key: &key,
            };
            scan.everything(&repo.head_before)
                .map_err(|error| repo.git_failed(&daemon, &error))
        });
        found.extend(secrets.await?);
    }
    found.retain(|secret| !daemon.pull_requests().is_passed(session, &secret.id));
    if found.is_empty() {
        return Ok(());
    }
    let more_secrets = keep_the_first(&mut found);
    Err(RpcError::cant_open(CantOpenData {
        secrets: found,
        more_secrets,
        ..CantOpenData::because(CantOpenReason::Secret)
    }))
}
