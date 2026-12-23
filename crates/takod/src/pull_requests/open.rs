use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::git_host::{HostNotReadyData, NotReadyReason};
use tako_protocol::pull_request::{
    CantOpenData, CantOpenReason, PossibleSecret, PullRequestOpenParams, PullRequests,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use super::draft::{self, Read, RepoRead};
use super::scan::{Scan, keep_the_first};
use super::send::{self, RepoToSend};
use crate::daemon::Daemon;
use crate::git_host_methods::in_background;
use crate::git_hosts::HeadBranch;
use crate::git_hosts::repo_host::PushTo;
use crate::repo_folder::RepoFolder;

pub async fn open(
    daemon: Arc<Daemon>,
    params: PullRequestOpenParams,
) -> Result<PullRequests, RpcError> {
    let session = params.session;
    daemon.refuse_new_work()?;
    daemon.session_file(&session)?;
    let store = daemon.pull_requests();
    let Ok(turn) = store.turn(&session).try_lock_owned() else {
        return Ok(store.last_told(&session));
    };
    let read = draft::read(&daemon, &session).await?;
    let revision = read.state.draft.revision;
    if revision != params.revision {
        return Err(refused(CantOpenReason::Revision, None));
    }
    refuse_an_unfinished_draft(&daemon, &read)?;
    let included = read.repos.into_iter().filter(|repo| repo.row.included);
    let ready = futures::future::try_join_all(
        included.map(|repo| ready_to_send(Arc::clone(&daemon), repo)),
    )
    .await?;
    store.pass_secrets(&session, params.passed_secrets);
    refuse_secrets(&daemon, &session, &ready).await?;
    let read_again = draft::read(&daemon, &session).await?;
    if read_again.state.draft.revision != revision {
        return Err(refused(CantOpenReason::Revision, None));
    }
    refuse_an_arm_in_a_turn(&daemon, &session)?;
    daemon.refuse_new_work()?;
    let sending = send::start(&daemon, &session, turn, &ready);
    let state = send::tell_apps(&daemon, &session).await;
    tokio::spawn(send::send(daemon, sending, ready));
    Ok(state)
}

fn refused(reason: CantOpenReason, repo: Option<RepoId>) -> RpcError {
    RpcError::cant_open(CantOpenData {
        repo,
        ..CantOpenData::because(reason)
    })
}

fn refuse_an_unfinished_draft(daemon: &Daemon, read: &Read) -> Result<(), RpcError> {
    let included = || read.repos.iter().filter(|repo| repo.row.included);
    if included().next().is_none() {
        return Err(refused(CantOpenReason::NoRepo, None));
    }
    if read.state.draft.summary.trim().is_empty() {
        return Err(refused(CantOpenReason::NoSummary, None));
    }
    refuse_an_arm_in_a_turn(daemon, &read.state.session)?;
    let elsewhere = included().find(|repo| repo.row.on_other_branch);
    if let Some(repo) = elsewhere {
        let id = Some(repo.target.repo.clone());
        return Err(refused(CantOpenReason::OtherBranch, id));
    }
    match included().find(|repo| repo.row.several_push_urls) {
        Some(repo) => {
            let id = Some(repo.target.repo.clone());
            Err(refused(CantOpenReason::SeveralPushUrls, id))
        }
        None => Ok(()),
    }
}

fn refuse_an_arm_in_a_turn(daemon: &Daemon, session: &SessionId) -> Result<(), RpcError> {
    let working = daemon.arms().working();
    let of_the_session = daemon.arms().of_session(session);
    if of_the_session.iter().any(|arm| working.contains(arm)) {
        return Err(refused(CantOpenReason::ArmInTurn, None));
    }
    Ok(())
}

async fn ready_to_send(daemon: Arc<Daemon>, read: RepoRead) -> Result<Arc<RepoToSend>, RpcError> {
    let RepoRead { target, row, facts } = read;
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
            title: row.title,
            worktree_revision: row.worktree_revision,
            hooks: facts.hooks,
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
