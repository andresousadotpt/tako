use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::arm::{ArmId, NewWorktreeUpdate};

use super::file::SavedRepo;
use super::merged_with_no_pr::Merge;
use super::send::tell_apps;
use crate::arms::place::Place;
use crate::attach_methods::{arm_record, stop_runner};
use crate::daemon::Daemon;
use crate::git::base_branch::BaseBranch;
use crate::git::{GitError, remote_head};
use crate::git_host_methods::in_background;
use crate::repo_folder::RepoFolder;
use crate::sessions::file::SessionFile;
use crate::trust_methods;
use crate::worktrees::live::{self, Target};
use crate::worktrees::merged::CommittedWork;
use crate::worktrees::{self, NewWorktree, Worktree, next_branch};

pub async fn after_a_merge(
    daemon: &Arc<Daemon>,
    arm: &ArmId,
) -> Result<Option<NewWorktreeUpdate>, RpcError> {
    let Some(file) = session_with_a_merged(daemon, arm) else {
        return Ok(None);
    };
    let turn = daemon.pull_requests().turn(&file.session);
    let _no_push = turn.lock().await;
    let Some(file) = session_with_a_merged(daemon, arm) else {
        return Ok(None);
    };
    let target = live::targets(&file)
        .into_iter()
        .find(|target| target.arms.contains(arm));
    let Some((target, merged)) = target.and_then(|target| {
        let merged = target.merged.clone()?;
        Some((target, merged))
    }) else {
        return Ok(None);
    };
    for arm in &target.arms {
        stop_runner(daemon, arm).await?;
    }
    let (worktree, base) = create(daemon, arm, &target, merged).await?;
    trust_methods::arm::remember_new_worktree(
        daemon,
        &target.session,
        &target.repo,
        &worktree.worktree,
    )
    .await;
    daemon.worktrees().forget(&target.shown());
    daemon.change_session(&target.session, |file| {
        for arm in &target.arms {
            if let Some(record) = file.arm_mut(arm) {
                record.place = Some(Place::from(worktree.clone()));
                record.merged_at = None;
            }
        }
    });
    let had_a_pull_request = daemon
        .pull_requests()
        .saved(&target.session)
        .has_a_pull_request(&target.worktree);
    if !had_a_pull_request {
        forget_the_merge(daemon, &target);
    }
    Ok(base.map(|base| NewWorktreeUpdate {
        repo: target.repo,
        base: base.branch,
        is_newest: base.is_newest,
        had_a_pull_request,
    }))
}

fn forget_the_merge(daemon: &Arc<Daemon>, target: &Target) {
    daemon.pull_requests().change(&target.session, |saved| {
        saved.repo_mut(&target.worktree).merged_with_no_pr = None;
    });
    let (daemon, session) = (Arc::clone(daemon), target.session.clone());
    tokio::spawn(async move { tell_apps(&daemon, &session).await });
}

fn session_with_a_merged(daemon: &Daemon, arm: &ArmId) -> Option<SessionFile> {
    let (file, record) = arm_record(daemon, arm).ok()?;
    record.merged_at.is_some().then_some(file)
}

enum MergedInto {
    BaseOfThePullRequest(String),
    BaseWithNoPr(Merge),
}

impl MergedInto {
    fn of(repo: &SavedRepo) -> Option<MergedInto> {
        let of_the_pull_request = repo.pull_request.as_ref().map(|opened| opened.base.clone());
        of_the_pull_request
            .map(MergedInto::BaseOfThePullRequest)
            .or_else(|| repo.merge().cloned().map(MergedInto::BaseWithNoPr))
    }

    fn newest(self, folder: &RepoFolder) -> Result<Base, RpcError> {
        match self {
            MergedInto::BaseOfThePullRequest(branch) => newest(folder, branch),
            MergedInto::BaseWithNoPr(merge) => newest_with_your_changes(folder, &merge),
        }
    }
}

struct Base {
    branch: String,
    commit: Option<String>,
    is_newest: bool,
}

async fn create(
    daemon: &Arc<Daemon>,
    arm: &ArmId,
    target: &Target,
    merged: CommittedWork,
) -> Result<(Worktree, Option<Base>), RpcError> {
    let saved = daemon.pull_requests().saved(&target.session);
    let merged_into = saved.repo(&target.worktree).and_then(MergedInto::of);
    let first = NewWorktree::for_arm(
        &daemon.config().home,
        &merged.folder,
        &target.repo,
        &target.session,
        arm,
    );
    let (repo, worktree) = (target.repo.clone(), target.worktree.clone());
    let folder = RepoFolder::of_worktree(Arc::clone(daemon), repo, merged.folder).await;
    in_background(move || {
        let failed = |error: GitError| folder.git_failed(error);
        let base = merged_into
            .map(|merged_into| merged_into.newest(&folder))
            .transpose()?;
        let new = NewWorktree {
            branch: next_branch(&folder.git, &folder.folder, &first.branch).map_err(failed)?,
            worktree,
            base: base.as_ref().and_then(|base| base.commit.clone()),
            base_branch: base.as_ref().map(|base| base.branch.clone()),
            ..first
        };
        let worktree = worktrees::create(&folder.git, &new).map_err(failed)?;
        Ok((worktree, base))
    })
    .await
}

fn newest(folder: &RepoFolder, branch: String) -> Result<Base, RpcError> {
    let settings = folder.git_settings()?;
    let Some(remote) = folder.remotes(&settings)?.base else {
        return Ok(Base {
            branch,
            commit: None,
            is_newest: false,
        });
    };
    let is_newest = is_fetched(folder, &remote, &branch);
    let commit = remote_head::commit_of(&folder.git, &folder.folder, &remote, &branch)
        .map_err(|error| folder.git_failed(error))?;
    Ok(Base {
        branch,
        commit,
        is_newest,
    })
}

fn newest_with_your_changes(folder: &RepoFolder, merge: &Merge) -> Result<Base, RpcError> {
    let BaseBranch { branch, remote } = &merge.base;
    let is_newest = remote
        .as_ref()
        .is_none_or(|remote| is_fetched(folder, remote, branch));
    let commit = merge
        .base
        .commit_with(&folder.git, &folder.folder, &merge.last_commit)
        .map_err(|error| folder.git_failed(error))?;
    Ok(Base {
        branch: branch.clone(),
        commit: commit.or_else(|| Some(merge.last_commit.clone())),
        is_newest,
    })
}

fn is_fetched(folder: &RepoFolder, remote: &str, branch: &str) -> bool {
    remote_head::fetch(&folder.git, &folder.folder, remote, branch)
        .inspect_err(|error| tracing::warn!(%error, "can't get the newest base branch, so an arm starts from the one on this Mac"))
        .is_ok()
}
