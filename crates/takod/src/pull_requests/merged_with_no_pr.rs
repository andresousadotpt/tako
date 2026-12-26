use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tako_protocol::RpcError;
use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::PullRequestEnd;
use tako_protocol::storage::RepoId;
use tako_protocol::types::{PullRequestsEnded, SessionId};

use super::file::SavedRepo;
use super::send::tell_apps;
use crate::daemon::Daemon;
use crate::git::base_branch::BaseBranch;
use crate::git::{GitError, commit, own_commits, remote_head};
use crate::git_host_methods::in_background;
use crate::git_hosts::repo_host::Remotes;
use crate::repo_folder::RepoFolder;
use crate::timestamp;
use crate::worktrees::live::{self, Target};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Merge {
    pub repo: RepoId,
    pub base: BaseBranch,
    pub last_commit: String,
    pub at: String,
}

struct Found {
    base: BaseBranch,
    last_commit: String,
}

impl Merge {
    pub fn shown(&self) -> PullRequestsEnded {
        PullRequestsEnded {
            how: PullRequestEnd::Merged,
            at: Some(self.at.clone()),
        }
    }

    fn is_still(&self, found: &Found) -> bool {
        self.base == found.base && self.last_commit == found.last_commit
    }
}

pub async fn look_in_open_sessions(daemon: &Arc<Daemon>) -> Vec<PathBuf> {
    let mut sessions = daemon.worktrees().viewed_sessions();
    sessions.sort();
    sessions.dedup();
    let mut newly_merged = Vec::new();
    for session in sessions {
        newly_merged.extend(look_in(daemon, &session).await);
    }
    newly_merged
}

enum News {
    None,
    Merged,
    NotMergedAnymore,
}

async fn look_in(daemon: &Arc<Daemon>, session: &SessionId) -> Vec<PathBuf> {
    let Ok(file) = daemon.session_file(session) else {
        return Vec::new();
    };
    let mut newly_merged = Vec::new();
    let mut has_news = false;
    for target in live::targets(&file) {
        let news = look_at(daemon, &target).await.unwrap_or_else(|error| {
            tracing::warn!(message = error.message, worktree = %target.worktree.display(), "can't tell if a branch is merged");
            News::None
        });
        has_news |= !matches!(news, News::None);
        if matches!(news, News::Merged) {
            newly_merged.push(target.worktree);
        }
    }
    if has_news {
        tell_apps(daemon, session).await;
    }
    newly_merged
}

async fn look_at(daemon: &Arc<Daemon>, target: &Target) -> Result<News, RpcError> {
    let store = daemon.pull_requests();
    let is_gone = target.merged.is_some() || !target.worktree.is_dir();
    let turn = store.turn(&target.session);
    let Ok(_no_push) = turn.try_lock() else {
        return Ok(News::None);
    };
    let saved = store.saved(&target.session);
    if is_gone || saved.has_a_pull_request(&target.worktree) {
        return Ok(News::None);
    }
    let known_base = saved
        .repo(&target.worktree)
        .and_then(|repo| repo.base.clone());
    let (repo, worktree) = (target.repo.clone(), target.worktree.clone());
    let folder = RepoFolder::of_worktree(Arc::clone(daemon), repo, worktree).await;
    let looked_at = target.clone();
    let found = in_background(move || find(&folder, &looked_at, known_base)).await?;
    if daemon.session_file(&target.session).is_err() {
        return Ok(News::None);
    }
    Ok(remember(daemon, target, found))
}

fn remember(daemon: &Daemon, target: &Target, found: Option<Found>) -> News {
    let store = daemon.pull_requests();
    let saved = store.saved(&target.session);
    let known = saved.repo(&target.worktree).and_then(SavedRepo::merge);
    match (known, found) {
        (None, None) => News::None,
        (Some(known), Some(found)) if known.is_still(&found) => News::None,
        (_, Some(found)) => {
            store.change(&target.session, |saved| {
                let repo = saved.repo_mut(&target.worktree);
                repo.keeps_worktree = false;
                repo.merged_with_no_pr = Some(Merge {
                    repo: target.repo.clone(),
                    base: found.base,
                    last_commit: found.last_commit,
                    at: timestamp::now(),
                });
            });
            News::Merged
        }
        (Some(_), None) => {
            store.change(&target.session, |saved| {
                saved.repo_mut(&target.worktree).merged_with_no_pr = None;
            });
            store.leave_worktree(&target.session, &target.worktree, None);
            News::NotMergedAnymore
        }
    }
}

fn find(
    folder: &RepoFolder,
    target: &Target,
    known_base: Option<String>,
) -> Result<Option<Found>, RpcError> {
    let failed = |error: GitError| folder.git_failed(error);
    let Some(last_commit) = last_own_commit(folder, target).map_err(failed)? else {
        return Ok(None);
    };
    let settings = folder.git_settings()?;
    let remotes = folder.remotes(&settings)?;
    if can_have_a_pull_request(&remotes, settings.host) {
        return Ok(None);
    }
    let base = base_branch(folder, target, remotes.base, known_base).map_err(failed)?;
    let Some(base) = base else {
        return Ok(None);
    };
    let merged = base
        .commit_with(&folder.git, &folder.folder, &last_commit)
        .map_err(failed)?;
    Ok(merged.map(|_| Found { base, last_commit }))
}

fn last_own_commit(folder: &RepoFolder, target: &Target) -> Result<Option<String>, GitError> {
    let (git, worktree) = (&folder.git, folder.folder.as_path());
    let head = commit::head(git, worktree)?;
    let is_its_work = own_commits::has_any(git, worktree, &target.base, &head)?
        && commit::branch(git, worktree)?.as_ref() == Some(&target.branch);
    Ok(is_its_work.then_some(head))
}

fn can_have_a_pull_request(remotes: &Remotes, type_you_set: Option<HostType>) -> bool {
    let host_type = remotes.host_type(type_you_set);
    host_type.and_then(HostType::cli).is_some()
}

fn base_branch(
    folder: &RepoFolder,
    target: &Target,
    remote: Option<String>,
    known_base: Option<String>,
) -> Result<Option<BaseBranch>, GitError> {
    let default = match &remote {
        Some(remote) => remote_head::known(&folder.git, &folder.folder, remote)?,
        None => None,
    };
    let branch = default
        .or(known_base)
        .or_else(|| target.base_branch.clone());
    Ok(branch.map(|branch| BaseBranch { branch, remote }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_hosts::HostRepo;

    fn on(host: Option<&str>) -> Remotes {
        Remotes {
            names: vec!["origin".to_string()],
            base: Some("origin".to_string()),
            repo: host.and_then(|host| HostRepo::new(host, "acme/api")),
            on_no_host: None,
        }
    }

    #[test]
    fn only_a_repo_on_github_or_gitlab_can_have_a_pull_request() {
        let your_own = Some("git.example.com");
        assert!(can_have_a_pull_request(&on(Some("github.com")), None));
        let on_gitlab = Some(HostType::Gitlab);
        assert!(can_have_a_pull_request(&on(your_own), on_gitlab));
        assert!(!can_have_a_pull_request(&on(your_own), None));
        let on_another = Some(HostType::Other);
        assert!(!can_have_a_pull_request(&on(your_own), on_another));
        assert!(!can_have_a_pull_request(&on(None), None));
        assert!(!can_have_a_pull_request(&on(None), on_gitlab));
    }
}
