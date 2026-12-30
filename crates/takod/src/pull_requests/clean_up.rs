use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::pull_request::PullRequestEnd;
use tako_protocol::session::{ConfirmedWorktree, UncommittedWorktree};
use tako_protocol::types::SessionId;

use super::file::{Saved, SavedRepo};
use super::merged_with_no_pr::Merge;
use super::send::tell_apps;
use crate::attach_methods::stop_runner;
use crate::daemon::Daemon;
use crate::git::{Git, GitError, commit};
use crate::git_host_methods::in_background;
use crate::session_delete::{in_the_worktree, removal_of};
use crate::sessions::file::SessionFile;
use crate::worktree_methods::git_failed_in;
use crate::worktrees;
use crate::worktrees::live::{self, Target};
use crate::worktrees::loss::{self, Loss};
use crate::worktrees::merged;
use crate::worktrees::remove::{self, Removal};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    Removed,
    InUse,
    HasNewCommits,
    WouldLose(Box<UncommittedWorktree>),
    Unchecked,
}

#[derive(Default)]
pub struct CleanUps {
    last: HashMap<PathBuf, Outcome>,
}

impl CleanUps {
    pub fn look_again_at(&mut self, newly_merged: &[PathBuf]) {
        for worktree in newly_merged {
            self.last.remove(worktree);
        }
    }

    pub async fn run(&mut self, daemon: &Arc<Daemon>) {
        let merged = daemon.pull_requests().merged_worktrees();
        self.last
            .retain(|worktree, _| merged.iter().any(|(_, known)| known == worktree));
        for (session, worktree) in merged {
            if self.is_due(daemon, &session, &worktree)
                && let Some(outcome) = try_one(daemon, &session, &worktree).await
            {
                self.last.insert(worktree, outcome);
            }
        }
    }

    fn is_due(&self, daemon: &Daemon, session: &SessionId, worktree: &Path) -> bool {
        match self.last.get(worktree) {
            None | Some(Outcome::InUse) => true,
            Some(Outcome::Removed) => false,
            Some(Outcome::HasNewCommits | Outcome::WouldLose(_) | Outcome::Unchecked) => {
                !daemon.worktrees().viewers_of(session).is_empty()
            }
        }
    }
}

async fn try_one(daemon: &Arc<Daemon>, session: &SessionId, worktree: &Path) -> Option<Outcome> {
    let store = daemon.pull_requests();
    let turn = store.turn(session);
    let (outcome, is_news) = {
        let Ok(_no_push) = turn.try_lock() else {
            return Some(Outcome::InUse);
        };
        if store.keeps_worktree(session, worktree) {
            return None;
        }
        let outcome = remove_if_safe(daemon, session, worktree, None).await;
        let outcome = outcome.unwrap_or_else(|error| {
            tracing::warn!(message = error.message, worktree = %worktree.display(), "can't remove a merged worktree");
            Outcome::Unchecked
        });
        let is_news = remember(daemon, session, worktree, &outcome);
        (outcome, is_news)
    };
    if is_news {
        tell_apps(daemon, session).await;
    }
    Some(outcome)
}

pub async fn keep(daemon: &Daemon, session: &SessionId, worktree: &Path) {
    let store = daemon.pull_requests();
    let turn = store.turn(session);
    let _no_check = turn.lock().await;
    store.change(session, |saved| {
        saved.repo_mut(worktree).keeps_worktree = true;
    });
    store.leave_worktree(session, worktree, None);
}

pub async fn remove_and_lose(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    confirmed: &ConfirmedWorktree,
) -> Result<(), RpcError> {
    let worktree = &confirmed.worktree;
    let turn = daemon.pull_requests().turn(session);
    let outcome = {
        let _no_push = turn.lock().await;
        let outcome = remove_if_safe(daemon, session, worktree, Some(confirmed.revision)).await?;
        remember(daemon, session, worktree, &outcome);
        outcome
    };
    match outcome {
        Outcome::Removed => Ok(()),
        Outcome::WouldLose(_) => Err(RpcError::invalid_request(
            "The worktree changed. Look again before you delete it.",
        )),
        Outcome::InUse => Err(RpcError::invalid_request(
            "An arm or a shell still uses the worktree.",
        )),
        Outcome::HasNewCommits => Err(RpcError::invalid_request(
            "The worktree has commits that aren't merged.",
        )),
        Outcome::Unchecked => Err(RpcError::invalid_request(
            "tako can't check the worktree, because the repo's folder is gone.",
        )),
    }
}

fn remember(daemon: &Daemon, session: &SessionId, worktree: &Path, outcome: &Outcome) -> bool {
    let left = match outcome {
        Outcome::WouldLose(work) => Some((**work).clone()),
        _ => None,
    };
    let is_news = daemon
        .pull_requests()
        .leave_worktree(session, worktree, left);
    is_news || *outcome == Outcome::Removed
}

async fn remove_if_safe(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    worktree: &Path,
    may_lose: Option<u64>,
) -> Result<Outcome, RpcError> {
    let file = daemon.session_file(session)?;
    let saved = daemon.pull_requests().saved(session);
    let Some((target, merged)) = merged_target(&file, &saved, worktree) else {
        return Ok(Outcome::Removed);
    };
    if is_in_use(daemon, &file, &target) {
        return Ok(Outcome::InUse);
    }
    let removal = removal_of(daemon, &file, &target);
    let check = Check {
        removal: removal.clone(),
        merged,
        may_lose,
    };
    let commit = match check.run(daemon).await? {
        Ok(commit) => commit,
        Err(outcome) => return Ok(outcome),
    };
    keep_the_change(daemon, &target, &removal, &commit).await?;
    mark(daemon, &target, Some(&commit));
    let removed = stop_and_remove(daemon, &target, &check).await;
    if !matches!(removed, Ok(Outcome::Removed)) {
        mark(daemon, &target, None);
        return removed;
    }
    daemon.worktrees().forget(&target.shown());
    if let Err(error) = live::read(
        daemon,
        &live::target_of_worktree(daemon, worktree).unwrap_or(target),
        None,
    )
    .await
    {
        tracing::warn!(%error, "can't read a merged change");
    }
    removed
}

#[derive(Clone)]
enum Merged {
    PullRequestWith(Vec<String>),
    WithNoPr(Merge),
}

impl Merged {
    fn of(repo: &SavedRepo) -> Option<Merged> {
        if let Some(merge) = repo.merge() {
            return Some(Merged::WithNoPr(merge.clone()));
        }
        let ended = repo
            .ended
            .as_ref()
            .filter(|ended| ended.how == PullRequestEnd::Merged)?;
        let commits = [Some(&ended.last_commit), repo.pushed.as_ref()];
        Some(Merged::PullRequestWith(
            commits.into_iter().flatten().cloned().collect(),
        ))
    }

    fn has(&self, git: &Git, worktree: &Path, head: &String) -> Result<bool, GitError> {
        match self {
            Merged::PullRequestWith(commits) => Ok(commits.contains(head)),
            Merged::WithNoPr(merge) if merge.last_commit != *head => Ok(false),
            Merged::WithNoPr(merge) => {
                let base = merge.base.commit_with(git, worktree, head)?;
                Ok(base.is_some())
            }
        }
    }
}

fn merged_target(file: &SessionFile, saved: &Saved, worktree: &Path) -> Option<(Target, Merged)> {
    let merged = Merged::of(saved.repo(worktree)?)?;
    let target = live::targets(file)
        .into_iter()
        .find(|target| target.worktree == worktree && target.merged.is_none())?;
    Some((target, merged))
}

pub fn is_merged(repo: &SavedRepo) -> bool {
    Merged::of(repo).is_some()
}

fn is_in_use(daemon: &Daemon, file: &SessionFile, target: &Target) -> bool {
    let arms = daemon.arms();
    let working = arms.working();
    let arm_is_in_use = target.arms.iter().any(|arm| {
        let has_a_queue = file.arm(arm).is_some_and(|record| !record.queue.is_empty());
        has_a_queue || arms.is_attached(arm) || working.contains(arm)
    });
    let shells = daemon.terminals().running_in(&file.session);
    let shell_is_open = shells
        .iter()
        .any(|shell| shell.folder.starts_with(&target.worktree));
    arm_is_in_use || shell_is_open
}

#[derive(Clone)]
struct Check {
    removal: Removal,
    merged: Merged,
    may_lose: Option<u64>,
}

impl Check {
    async fn run(&self, daemon: &Daemon) -> Result<Result<String, Outcome>, RpcError> {
        let git = daemon.git().await;
        let check = self.clone();
        in_the_worktree(daemon, &self.removal.repo, move || check.with(&git)).await
    }

    fn with(&self, git: &Git) -> Result<Result<String, Outcome>, GitError> {
        match loss::of(git, &self.removal)? {
            Loss::Work(work) if self.may_lose != Some(work.revision) => {
                return Ok(Err(Outcome::WouldLose(Box::new(work))));
            }
            Loss::Unchecked(_) => return Ok(Err(Outcome::Unchecked)),
            Loss::Work(_) | Loss::Nothing => {}
        }
        let worktree = &self.removal.worktree;
        let head = commit::head(git, worktree)?;
        let is_on_its_branch =
            commit::branch(git, worktree)?.as_ref() == Some(&self.removal.branch);
        if is_on_its_branch && self.merged.has(git, worktree, &head)? {
            Ok(Ok(head))
        } else {
            Ok(Err(Outcome::HasNewCommits))
        }
    }

    fn remove(&self, git: &Git) -> Result<Outcome, GitError> {
        let last_commit = match self.with(git)? {
            Ok(last_commit) => last_commit,
            Err(outcome) => return Ok(outcome),
        };
        remove::remove(git, &self.removal)?;
        remove::delete_branch_at(git, &self.removal, &last_commit)?;
        worktrees::make_folder(&self.removal.worktree)?;
        Ok(Outcome::Removed)
    }
}

async fn keep_the_change(
    daemon: &Arc<Daemon>,
    target: &Target,
    removal: &Removal,
    commit: &str,
) -> Result<(), RpcError> {
    let inputs = live::story_inputs(daemon, target)
        .await
        .map_err(|error| git_failed_in(daemon, &target.repo, &error))?;
    let story = target.merged_story(&daemon.config().home);
    in_background(move || {
        if let Some(path) = story {
            merged::save_story(&path, &inputs).map_err(|error| {
                RpcError::internal(format!("Can't save the merged story: {error}"))
            })?;
        }
        Ok(())
    })
    .await?;
    let git = daemon.git().await;
    let (removal, commit) = (removal.clone(), commit.to_string());
    in_the_worktree(daemon, &target.repo, move || {
        merged::keep_commits(
            &git,
            &removal.folder,
            &removal.branch,
            &removal.base,
            &commit,
        )
    })
    .await
}

fn mark(daemon: &Daemon, target: &Target, commit: Option<&str>) {
    daemon.change_session(&target.session, |file| {
        for arm in &target.arms {
            if let Some(record) = file.arm_mut(arm) {
                record.merged_at = commit.map(str::to_string);
            }
        }
    });
}

async fn stop_and_remove(
    daemon: &Arc<Daemon>,
    target: &Target,
    check: &Check,
) -> Result<Outcome, RpcError> {
    for arm in &target.arms {
        if stop_runner(daemon, arm).await.is_err() {
            return Ok(Outcome::InUse);
        }
    }
    let real: Vec<PathBuf> = fs::canonicalize(&target.worktree).into_iter().collect();
    daemon.language_servers().hold(&real).await;
    daemon.ghost_predictions().stop_all().await;
    let git = daemon.git().await;
    let check = check.clone();
    let removed = in_the_worktree(daemon, &target.repo, move || check.remove(&git)).await;
    daemon.language_servers().forget(&real);
    removed
}
