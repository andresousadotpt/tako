use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;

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

pub async fn after_a_merge(daemon: &Arc<Daemon>, arm: &ArmId) -> Result<(), RpcError> {
    let Some(file) = session_with_a_merged(daemon, arm) else {
        return Ok(());
    };
    let turn = daemon.pull_requests().turn(&file.session);
    let _no_push = turn.lock().await;
    let Some(file) = session_with_a_merged(daemon, arm) else {
        return Ok(());
    };
    let target = live::targets(&file)
        .into_iter()
        .find(|target| target.arms.contains(arm));
    let Some((target, merged)) = target.and_then(|target| {
        let merged = target.merged.clone()?;
        Some((target, merged))
    }) else {
        return Ok(());
    };
    for arm in &target.arms {
        stop_runner(daemon, arm).await?;
    }
    let worktree = create(daemon, arm, &target, merged).await?;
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
    Ok(())
}

fn session_with_a_merged(daemon: &Daemon, arm: &ArmId) -> Option<SessionFile> {
    let (file, record) = arm_record(daemon, arm).ok()?;
    record.merged_at.is_some().then_some(file)
}

async fn create(
    daemon: &Arc<Daemon>,
    arm: &ArmId,
    target: &Target,
    merged: MergedWork,
) -> Result<Worktree, RpcError> {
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
        let commit = match base {
            Some(base) => newest(&folder, &base)?,
            None => None,
        };
        let new = NewWorktree {
            branch: next_branch(&folder.git, &folder.folder, &first.branch).map_err(failed)?,
            worktree,
            base: commit,
            ..first
        };
        worktrees::create(&folder.git, &new).map_err(failed)
    })
    .await
}

fn newest(folder: &RepoFolder, branch: &str) -> Result<Option<String>, RpcError> {
    let settings = folder.git_settings()?;
    let Some(remote) = folder.remotes(&settings)?.base else {
        return Ok(None);
    };
    if let Err(error) = remote_head::fetch(&folder.git, &folder.folder, &remote, branch) {
        tracing::warn!(%error, "can't get the newest base branch, so an arm starts from the one on this Mac");
    }
    remote_head::commit_of(&folder.git, &folder.folder, &remote, branch)
        .map_err(|error| folder.git_failed(error))
}
