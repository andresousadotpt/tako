mod scratch_folder;

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::session::{
    ConfirmedWorktree, GoneRepo, KeptBranch, SessionDeleteParams, SessionDeleteResult,
    UncommittedChangesData, UncommittedWorktree,
};
use tako_protocol::storage::RepoId;
use tako_protocol::terminal::TerminalsRunningData;
use tako_protocol::types::SessionId;

use self::scratch_folder::Taken;
use crate::arm_methods;
use crate::arms::attach::arm_works;
use crate::daemon::Daemon;
use crate::git::{Git, GitError};
use crate::language_servers;
use crate::params::field;
use crate::pull_request_story;
use crate::pull_requests::check;
use crate::scratch;
use crate::sessions::TakenOut;
use crate::sessions::file::SessionFile;
use crate::terminal_methods;
use crate::worktree_methods::git_failed_in;
use crate::worktrees::WORKTREES;
use crate::worktrees::live::{self, Target};
use crate::worktrees::loss::{self, Loss};
use crate::worktrees::merged;
use crate::worktrees::place::is_missing;
use crate::worktrees::remove::{self, Removal};

pub async fn delete(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<SessionDeleteResult, RpcError> {
    let params = SessionDeleteParams {
        session: field(params.as_ref(), "session")?,
        discard: field(params.as_ref(), "discard")?,
        delete_anyway: field(params.as_ref(), "delete_anyway")?,
        end_terminals: field(params.as_ref(), "end_terminals")?,
    };
    delete_confirmed(&daemon, params).await
}

pub async fn delete_with_its_work(
    daemon: &Arc<Daemon>,
    session: &SessionId,
) -> Result<(), RpcError> {
    let file = daemon.session_file(session)?;
    let lost = what_would_be_lost(daemon, &file).await?;
    let worktrees = lost.worktrees.into_iter().map(|work| ConfirmedWorktree {
        worktree: work.worktree,
        revision: work.revision,
    });
    let scratch = lost.scratch.into_iter().map(|files| ConfirmedWorktree {
        worktree: files.folder,
        revision: files.revision,
    });
    let running = daemon.terminals().running_in(session).into_iter();
    let params = SessionDeleteParams {
        session: session.clone(),
        discard: worktrees.chain(scratch).collect(),
        delete_anyway: lost.gone.into_iter().map(|gone| gone.folder).collect(),
        end_terminals: running.map(|running| running.terminal).collect(),
    };
    delete_confirmed(daemon, params).await?;
    Ok(())
}

async fn delete_confirmed(
    daemon: &Arc<Daemon>,
    params: SessionDeleteParams,
) -> Result<SessionDeleteResult, RpcError> {
    daemon.session_file(&params.session)?;
    let turn = daemon.pull_requests().turn(&params.session);
    let _no_push = turn.lock().await;
    let file = daemon.session_file(&params.session)?;
    refuse_a_name_with_a_path(&file.session)?;
    for record in &file.arms {
        daemon.arms().until_saved(&record.arm).await;
    }
    refuse_busy(daemon, &file)?;
    let lost = what_would_be_lost(daemon, &file).await?;
    refuse_running_terminals(daemon, &params, &lost)?;
    refuse_to_lose_work(&lost, &params)?;
    let taken = take_out_if_idle(daemon, &params, &lost)?;
    let folders = real_folders_to_delete(daemon, &taken.file);
    match delete_everything(daemon, &taken.file, &params, &folders).await {
        Ok(kept_branches) => {
            daemon.language_servers().forget(&folders);
            daemon.session_deleted(&params.session);
            daemon.forget_scratch_folder_of(&taken.file);
            language_servers::remove_unused_cargo_folders(daemon, &taken.file).await;
            Ok(SessionDeleteResult { kept_branches })
        }
        Err(error) => {
            daemon.language_servers().release(&folders);
            daemon.put_back_session(taken);
            Err(error)
        }
    }
}

fn refuse_a_name_with_a_path(session: &SessionId) -> Result<(), RpcError> {
    let mut parts = Path::new(&session.0).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(name)), None) if name == session.0.as_str() => Ok(()),
        _ => Err(RpcError::internal(format!(
            "Can't delete the session {session}: its name isn't a folder name."
        ))),
    }
}

fn take_out_if_idle(
    daemon: &Daemon,
    params: &SessionDeleteParams,
    lost: &UncommittedChangesData,
) -> Result<TakenOut, RpcError> {
    let session = &params.session;
    refuse_busy(daemon, &daemon.session_file(session)?)?;
    refuse_running_terminals(daemon, params, lost)?;
    daemon
        .take_out_session(session)
        .ok_or_else(|| RpcError::not_found("session", &session.0))
}

fn refuse_busy(daemon: &Daemon, file: &SessionFile) -> Result<(), RpcError> {
    let arms = daemon.arms();
    for record in &file.arms {
        arms.refuse_attached(&record.arm)?;
    }
    let at_work = arms.working();
    let working = arms
        .of_session(&file.session)
        .into_iter()
        .find(|arm| at_work.contains(arm) || file.arm(arm).is_none());
    working.map_or(Ok(()), |arm| Err(arm_works(&arm)))
}

fn refuse_running_terminals(
    daemon: &Daemon,
    params: &SessionDeleteParams,
    lost: &UncommittedChangesData,
) -> Result<(), RpcError> {
    let running = daemon.terminals().running_in(&params.session);
    let is_confirmed = running
        .iter()
        .all(|running| params.end_terminals.contains(&running.terminal));
    if is_confirmed {
        Ok(())
    } else {
        Err(RpcError::terminals_running(TerminalsRunningData {
            terminals: running,
            changes_committed: is_all_committed(lost),
        }))
    }
}

fn is_all_committed(lost: &UncommittedChangesData) -> bool {
    lost.gone.is_empty()
        && lost.scratch.is_none()
        && lost.worktrees.iter().all(|work| work.files.is_empty())
}

fn refuse_to_lose_work(
    lost: &UncommittedChangesData,
    params: &SessionDeleteParams,
) -> Result<(), RpcError> {
    let is_confirmed = lost.worktrees.iter().all(|work| is_discarded(work, params))
        && lost.gone.iter().all(|gone| is_given_up(gone, params))
        && lost
            .scratch
            .iter()
            .all(|files| scratch_folder::is_confirmed(files, params));
    if is_confirmed {
        Ok(())
    } else {
        Err(RpcError::uncommitted_changes(lost.clone()))
    }
}

fn is_discarded(work: &UncommittedWorktree, params: &SessionDeleteParams) -> bool {
    params
        .discard
        .iter()
        .any(|seen| seen.worktree == work.worktree && seen.revision == work.revision)
}

fn is_given_up(gone: &GoneRepo, params: &SessionDeleteParams) -> bool {
    params.delete_anyway.contains(&gone.folder)
}

async fn what_would_be_lost(
    daemon: &Daemon,
    file: &SessionFile,
) -> Result<UncommittedChangesData, RpcError> {
    let mut lost = UncommittedChangesData {
        scratch: scratch_folder::files_to_lose(daemon, file).await?,
        ..UncommittedChangesData::default()
    };
    for target in live::targets(file) {
        let removal = removal_of(daemon, file, &target);
        let git = daemon.git().await;
        match in_the_worktree(daemon, &target.repo, move || loss::of(&git, &removal)).await? {
            Loss::Nothing => {}
            Loss::Work(work) => lost.worktrees.push(work),
            Loss::Unchecked(gone) if lost.gone.contains(&gone) => {}
            Loss::Unchecked(gone) => lost.gone.push(gone),
        }
    }
    Ok(lost)
}

fn real_folders_to_delete(daemon: &Daemon, file: &SessionFile) -> Vec<PathBuf> {
    let home = &daemon.config().home;
    let scratch = scratch::own_folder(home, file);
    live::targets(file)
        .into_iter()
        .map(|target| target.worktree)
        .chain(scratch.filter(|folder| scratch::is_in_place(home, folder)))
        .filter_map(|folder| fs::canonicalize(folder).ok())
        .collect()
}

async fn delete_everything(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    params: &SessionDeleteParams,
    folders: &[PathBuf],
) -> Result<Vec<KeptBranch>, RpcError> {
    arm_methods::stop_arms_of(daemon, &file.session).await;
    check::stop(daemon, &file.session).await;
    terminal_methods::end_every_one_of(daemon, &file.session).await;
    refuse_to_lose_work(&what_would_be_lost(daemon, file).await?, params)?;
    daemon.language_servers().hold(folders).await;
    daemon.ghost_predictions().stop_all().await;
    let taken = scratch_folder::take_if_confirmed(daemon, file, params).await?;
    if matches!(taken, Taken::Unconfirmed) {
        let lost = what_would_be_lost(daemon, file).await?;
        return Err(RpcError::uncommitted_changes(lost));
    }
    let deleted = delete_worktrees_and_files(daemon, file, params).await;
    scratch_folder::finish(taken, deleted.is_ok()).await;
    deleted
}

async fn delete_worktrees_and_files(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    params: &SessionDeleteParams,
) -> Result<Vec<KeptBranch>, RpcError> {
    let mut kept = Vec::new();
    for target in live::targets(file) {
        let removal = removal_of(daemon, file, &target);
        let git = daemon.git().await;
        let confirmed = params.clone();
        let removed = in_the_worktree(daemon, &target.repo, move || {
            remove_if_confirmed(&git, &removal, &confirmed)
        });
        match removed.await? {
            Some(branches) => kept.extend(branches),
            None => {
                let lost = what_would_be_lost(daemon, file).await?;
                return Err(RpcError::uncommitted_changes(lost));
            }
        }
        daemon.worktrees().forget(&target.shown());
    }
    pull_request_story::forget_commits_of(daemon, file).await;
    for shown in live::everything_shown(file) {
        daemon.worktrees().forget(&shown.shown());
    }
    daemon.end_copies_of(&file.session).await;
    daemon
        .delete_session_files(&file.session)
        .map_err(|error| {
            RpcError::internal(format!("Can't delete the session's files: {error}"))
        })?;
    Ok(kept)
}

fn remove_if_confirmed(
    git: &Git,
    removal: &Removal,
    params: &SessionDeleteParams,
) -> Result<Option<Vec<KeptBranch>>, GitError> {
    let removed = remove_what_is_confirmed(git, removal, params)?;
    if removed.is_some() && !is_missing(&removal.folder) {
        merged::forget_commits_of(git, &removal.folder, &removal.session)?;
    }
    Ok(removed)
}

fn remove_what_is_confirmed(
    git: &Git,
    removal: &Removal,
    params: &SessionDeleteParams,
) -> Result<Option<Vec<KeptBranch>>, GitError> {
    match loss::of(git, removal)? {
        Loss::Work(work) if !is_discarded(&work, params) => Ok(None),
        Loss::Unchecked(gone) if !is_given_up(&gone, params) => Ok(None),
        Loss::Unchecked(_) => remove::remove_unchecked(removal).map(|()| Some(Vec::new())),
        Loss::Nothing | Loss::Work(_) => remove::remove(git, removal).map(Some),
    }
}

pub fn removal_of(daemon: &Daemon, file: &SessionFile, target: &Target) -> Removal {
    let folder = file.folder_of(&target.repo).unwrap_or(&target.worktree);
    Removal {
        worktrees: daemon.config().home.join(WORKTREES),
        session: file.session.clone(),
        worktree: target.worktree.clone(),
        folder: folder.to_path_buf(),
        repo: target.repo.clone(),
        branch: target.branch.clone(),
        base: target.base.clone(),
    }
}

pub async fn in_the_worktree<T: Send + 'static>(
    daemon: &Daemon,
    repo: &RepoId,
    work: impl FnOnce() -> Result<T, GitError> + Send + 'static,
) -> Result<T, RpcError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(GitError::Files(error.into())))
        .map_err(|error| git_failed_in(daemon, repo, &error))
}

#[cfg(test)]
mod tests;
