use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::{
    Draft, DraftRepo, LfsServer, MAX_FILES_TO_COMMIT, PullRequestEnd, PullRequests, RemoteOnNoHost,
    RemotePlace,
};
use tako_protocol::types::SessionId;
use tako_protocol::worktree::{Watching, Worktree};

use super::check;
use super::file::{Saved, SavedRepo};
use super::lfs::{self, Pushed};
use super::order::in_merge_order;
use crate::daemon::Daemon;
use crate::git::hooks::{self, Hooks};
use crate::git::{GitError, commit, remote_head, status, unpushed};
use crate::git_host_methods::in_background;
use crate::git_hosts::HostRepo;
use crate::git_hosts::repo_host::{PushTo, PushUrls, SSH};
use crate::repo_folder::RepoFolder;
use crate::worktree_methods::git_failed_in;
use crate::worktrees::live::{self, Target};
use crate::worktrees::stories;

const MAX_TITLE: usize = 255;

pub struct Read {
    pub state: PullRequests,
    pub repos: Vec<RepoRead>,
}

pub struct RepoRead {
    pub target: Target,
    pub row: DraftRepo,
    pub facts: Facts,
}

#[derive(Debug, Clone)]
pub struct Facts {
    pub head: String,
    pub has_remote: bool,
    remote_on_no_host: Option<RemoteOnNoHost>,
    pub branch: Option<String>,
    pub push_to: PushTo,
    pub lfs_server: LfsServer,
    pub hooks: Hooks,
    has_hooks: bool,
    to_commit: Vec<String>,
    base_repo: Option<HostRepo>,
    host_type: Option<HostType>,
    base: Option<Base>,
    new_commits: u32,
    own_commits: Option<u32>,
}

#[derive(Default)]
struct Known {
    base: Option<String>,
    pushed: Option<String>,
    last_before_the_end: Option<String>,
    has_a_pull_request: bool,
}

#[derive(Debug, Clone)]
struct Base {
    branch: String,
    was_asked_for: bool,
}

pub async fn read(daemon: &Arc<Daemon>, session: &SessionId) -> Result<Read, RpcError> {
    let file = daemon.session_file(session)?;
    let store = daemon.pull_requests();
    let of_the_story = stories::repo_order(daemon, &file);
    let before = store.saved(session);
    let of_the_check = before.check.map(|check| check.order).unwrap_or_default();
    let targets = in_merge_order(
        live::targets(&file),
        &before.order,
        &of_the_check,
        &of_the_story,
    );
    let reads = targets.iter().map(|target| read_repo(daemon, target));
    let read = futures::future::try_join_all(reads).await?;
    daemon.session_file(session)?;
    keep_bases(daemon, session, &targets, &read);
    let saved = store.saved(session);
    let repos: Vec<RepoRead> = targets
        .into_iter()
        .zip(read)
        .filter_map(|(target, read)| {
            let (worktree, facts) = read?;
            let row = row(&saved, &worktree, &facts);
            Some(RepoRead { target, row, facts })
        })
        .collect();
    let facts = check::facts(daemon, &file, saved.check.as_ref(), &repos).await;
    let rows: Vec<DraftRepo> = repos.iter().map(|repo| repo.row.clone()).collect();
    store.change(session, |saved| {
        saved.has_other_work = saved.has_a_merge_with_no_pr() && has_work_to_merge(&rows);
    });
    let draft = Draft {
        revision: 0,
        summary: saved.summary,
        order_reason: saved.check.and_then(|check| check.reason_for(&rows)),
        repos: rows,
    };
    Ok(Read {
        state: store.tell(session, draft, facts),
        repos,
    })
}

async fn read_repo(
    daemon: &Arc<Daemon>,
    target: &Target,
) -> Result<Option<(Worktree, Facts)>, RpcError> {
    let saved = daemon.pull_requests().saved(&target.session);
    if saved.exercises.contains(&target.worktree) {
        return Ok(None);
    }
    let worktree = read_worktree(daemon, target).await?;
    let known = saved
        .repo(&target.worktree)
        .map_or_else(Known::default, |repo| Known {
            base: repo.base.clone(),
            pushed: repo.pushed.clone(),
            last_before_the_end: repo.ended.as_ref().map(|ended| ended.last_commit.clone()),
            has_a_pull_request: repo.pull_request.is_some(),
        });
    let has_nothing_to_show = worktree.files.is_empty() && !known.has_a_pull_request;
    let has_no_folder = matches!(worktree.watching, Watching::Gone | Watching::Merged);
    let is_merged = saved
        .repo(&target.worktree)
        .and_then(SavedRepo::merge)
        .is_some_and(|merge| merge.last_commit == worktree.head);
    if has_nothing_to_show || has_no_folder || is_merged {
        return Ok(None);
    }
    let folder = RepoFolder::of_worktree(
        Arc::clone(daemon),
        target.repo.clone(),
        target.worktree.clone(),
    )
    .await;
    let started_from = target.base.clone();
    let facts = in_background(move || read_facts(&folder, known, &started_from)).await?;
    Ok(Some((worktree, facts)))
}

fn has_work_to_merge(rows: &[DraftRepo]) -> bool {
    let is_merged = |row: &DraftRepo| row.ended == Some(PullRequestEnd::Merged);
    rows.iter()
        .any(|row| !is_merged(row) || row.new_commits > 0)
}

pub async fn read_worktree(daemon: &Daemon, target: &Target) -> Result<Worktree, RpcError> {
    let read = live::read(daemon, target, None)
        .await
        .map_err(|error| git_failed_in(daemon, &target.repo, &error))?;
    match read.failure {
        Some(failure) => Err(RpcError::git_failed(failure)),
        None => Ok(read.worktree),
    }
}

fn read_facts(folder: &RepoFolder, known: Known, started_from: &str) -> Result<Facts, RpcError> {
    let settings = folder.git_settings()?;
    let remotes = folder.remotes(&settings)?;
    let (git, worktree) = (&folder.git, folder.folder.as_path());
    let failed = |error: GitError| folder.git_failed(error);
    let to_commit: Vec<String> = status::read(git, worktree)
        .map_err(failed)?
        .entries
        .into_iter()
        .filter(status::Entry::can_be_committed)
        .map(|entry| entry.path)
        .collect();
    let base = match &remotes.base {
        Some(remote) if remotes.repo.is_some() => {
            find_base(folder, remote, known.base).map_err(failed)?
        }
        _ => None,
    };
    let own_commits = match (&remotes.base, &base) {
        (Some(remote), Some(base)) => {
            remote_head::commits_it_lacks(git, worktree, started_from, remote, &base.branch)
                .map_err(failed)?
        }
        _ => None,
    };
    let head = commit::head(git, worktree).map_err(failed)?;
    let push_urls = PushUrls::read(git, worktree, &remotes.names).map_err(failed)?;
    let push_to = push_urls.push_to(SSH.as_ref());
    let hooks = if git.an_arm_can_write_its_hooks(worktree).map_err(failed)? {
        Hooks::Off
    } else {
        settings.git_hooks()
    };
    let unpushed = unpushed::commits(git, worktree, &head).map_err(failed)?;
    let lfs_server = match push_to.target() {
        Some(to) => {
            let pushed = Pushed {
                to,
                commits: &unpushed,
                to_commit: &to_commit,
            };
            lfs::server(git, worktree, &pushed, &folder.daemon.secret_values()).map_err(failed)?
        }
        None => LfsServer::None,
    };
    let branch = commit::branch(git, worktree).map_err(failed)?;
    let after_the_end = match (&known.last_before_the_end, &branch) {
        (Some(last), Some(branch)) => {
            unpushed::commits_after_the_end(git, worktree, &head, last, branch).map_err(failed)?
        }
        _ => None,
    };
    let new_commits = match (after_the_end, known.pushed) {
        (Some(commits), _) => commits,
        (None, Some(pushed)) if !unpushed.is_empty() => {
            unpushed::commits_after(git, worktree, &head, &pushed).map_err(failed)?
        }
        (None, _) => unpushed,
    };
    let known_values = folder.daemon.secret_values();
    let remote_on_no_host = remotes
        .on_no_host
        .clone()
        .or_else(|| push_urls.on_no_host(SSH.as_ref()));
    Ok(Facts {
        head,
        remote_on_no_host: remote_on_no_host.map(|remote| redacted(remote, &known_values)),
        new_commits: u32::try_from(new_commits.len()).unwrap_or(u32::MAX),
        has_remote: !remotes.names.is_empty(),
        branch,
        push_to,
        lfs_server,
        hooks,
        has_hooks: hooks::has_any(git, worktree).map_err(failed)?,
        to_commit,
        host_type: remotes.host_type(settings.host),
        base_repo: remotes.repo,
        base,
        own_commits,
    })
}

fn redacted(remote: RemoteOnNoHost, known_values: &[String]) -> RemoteOnNoHost {
    let redact = |text: &str| tako_redact::redact(text, known_values);
    let goes_to = match remote.goes_to {
        RemotePlace::Folder { path } => RemotePlace::Folder {
            path: redact(&path.to_string_lossy()).into(),
        },
        RemotePlace::Address { address } => RemotePlace::Address {
            address: redact(&address),
        },
        RemotePlace::Unknown => RemotePlace::Unknown,
    };
    RemoteOnNoHost {
        name: redact(&remote.name),
        goes_to,
    }
}

fn find_base(
    folder: &RepoFolder,
    remote: &str,
    known_base: Option<String>,
) -> Result<Option<Base>, GitError> {
    let (git, worktree) = (&folder.git, folder.folder.as_path());
    let known = remote_head::known(git, worktree, remote)?.or(known_base);
    if let Some(branch) = known {
        return Ok(Some(Base {
            branch,
            was_asked_for: false,
        }));
    }
    let asked = remote_head::ask(git, worktree, remote)
        .inspect_err(|error| tracing::warn!(%error, "can't read a remote's default branch"));
    Ok(asked.ok().map(|branch| Base {
        branch,
        was_asked_for: true,
    }))
}

fn keep_bases(
    daemon: &Daemon,
    session: &SessionId,
    targets: &[Target],
    read: &[Option<(Worktree, Facts)>],
) {
    daemon.pull_requests().change(session, |saved| {
        for (target, read) in targets.iter().zip(read) {
            let base = read.as_ref().and_then(|(_, facts)| facts.base.as_ref());
            if let Some(base) = base.filter(|base| base.was_asked_for) {
                saved.repo_mut(&target.worktree).base = Some(base.branch.clone());
            }
        }
    });
}

fn row(saved: &Saved, worktree: &Worktree, facts: &Facts) -> DraftRepo {
    let nothing_saved = SavedRepo::default();
    let known = saved.repo(&worktree.worktree).unwrap_or(&nothing_saved);
    let shown = facts.to_commit.len().min(MAX_FILES_TO_COMMIT);
    let more_files = u32::try_from(facts.to_commit.len() - shown).unwrap_or(u32::MAX);
    let is_clean_on = |commit: &Option<String>| {
        facts.to_commit.is_empty() && commit.as_ref() == Some(&facts.head)
    };
    DraftRepo {
        worktree: worktree.worktree.clone(),
        repo: worktree.repo.clone(),
        included: !known.left_out && facts.host_type != Some(HostType::Other),
        added_later: known.opens_later(),
        title: known
            .title
            .clone()
            .unwrap_or_else(|| first_line(&saved.summary)),
        commit_message: known.commit_message.clone(),
        branch: worktree.branch.clone().unwrap_or_default(),
        has_remote: facts.has_remote,
        remote_on_no_host: facts.remote_on_no_host.clone(),
        push_to: facts.push_to.target().map(|target| target.repo.to_string()),
        several_push_urls: facts.push_to == PushTo::SeveralUrls,
        lfs_server: facts.lfs_server.clone(),
        host: facts.base_repo.as_ref().map(|repo| repo.host.clone()),
        project: facts.base_repo.as_ref().map(|repo| repo.path.clone()),
        host_type: facts.host_type,
        base: facts.base.as_ref().map(|base| base.branch.clone()),
        worktree_revision: worktree.revision,
        files_to_commit: facts.to_commit[..shown].to_vec(),
        more_files,
        new_commits: facts.new_commits,
        own_commits: facts.own_commits,
        hooks_off: facts.hooks == Hooks::Off && facts.has_hooks,
        on_other_branch: facts.branch != worktree.branch,
        is_as_tako_left_it: is_clean_on(&known.committed),
        is_pushed: is_clean_on(&known.pushed),
        ended: known.how_it_ended(),
        failed: known.failed.clone(),
    }
}

pub fn first_line(summary: &str) -> String {
    let line = summary.trim().lines().next().unwrap_or_default();
    line.chars()
        .take(MAX_TITLE)
        .collect::<String>()
        .trim_end()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_starts_as_the_summarys_first_line() {
        assert_eq!(first_line("\n Retry uploads \r\nMore\n"), "Retry uploads");
        assert_eq!(first_line(" \n"), "");
        assert_eq!(first_line(&"é".repeat(300)).chars().count(), MAX_TITLE);
    }
}
