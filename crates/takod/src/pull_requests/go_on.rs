use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::arm::{ArmId, NewWorktreeUpdate};

use crate::attach_methods::{arm_record, stop_runner};
use crate::daemon::Daemon;
use crate::git::{GitError, remote_head};
use crate::git_host_methods::in_background;
use crate::repo_folder::RepoFolder;
use crate::sessions::file::SessionFile;
use crate::trust_methods;
use crate::worktrees::live::{self, Target};
use crate::worktrees::merged::MergedWork;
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
    trust_methods::arm::remember_new_worktree(daemon, &target.session, &worktree.worktree).await;
    daemon.worktrees().forget(&target.worktree);
    daemon.change_session(&target.session, |file| {
        for arm in &target.arms {
            if let Some(record) = file.arm_mut(arm) {
                record.worktree = Some(worktree.clone());
                record.merged_at = None;
            }
        }
    });
    Ok(base.map(|base| NewWorktreeUpdate {
        repo: target.repo,
        base: base.branch,
        is_newest: base.is_newest,
    }))
}

fn session_with_a_merged(daemon: &Daemon, arm: &ArmId) -> Option<SessionFile> {
    let (file, record) = arm_record(daemon, arm).ok()?;
    record.merged_at.is_some().then_some(file)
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
    merged: MergedWork,
) -> Result<(Worktree, Option<Base>), RpcError> {
    let saved = daemon.pull_requests().saved(&target.session);
    let base = saved
        .repo(&target.worktree)
        .and_then(|repo| Some(repo.pull_request.as_ref()?.base.clone()));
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
        let base = base.map(|branch| newest(&folder, branch)).transpose()?;
        let new = NewWorktree {
            branch: next_branch(&folder.git, &folder.folder, &first.branch).map_err(failed)?,
            worktree,
            base: base.as_ref().and_then(|base| base.commit.clone()),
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
    let fetched = remote_head::fetch(&folder.git, &folder.folder, &remote, &branch);
    if let Err(error) = &fetched {
        tracing::warn!(%error, "can't get the newest base branch, so an arm starts from the one on this Mac");
    }
    let commit = remote_head::commit_of(&folder.git, &folder.folder, &remote, &branch)
        .map_err(|error| folder.git_failed(error))?;
    Ok(Base {
        branch,
        commit,
        is_newest: fetched.is_ok(),
    })
}
