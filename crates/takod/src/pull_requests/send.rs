use std::future::Future;
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::git_host::HostType;
use tako_protocol::method;
use tako_protocol::pull_request::{
    FailedStep, FailedStepReason, LfsServer, OpenedPullRequest, PossibleSecret, PullRequestEnd,
    PullRequests, PushChange, PushPlace, SendStep,
};
use tako_protocol::types::SessionId;
use tokio::sync::OwnedMutexGuard;

use super::file::{Ended, Saved, SavedRepo};
use super::lfs::Pushed;
use super::links::{Links, with_links};
use super::scan::{Scan, keep_the_first};
use super::{body, draft, ended, lfs};
use crate::daemon::Daemon;
use crate::git::hooks::Hooks;
use crate::git::push::{self, Push, PushError};
use crate::git::{Git, GitError, commit, lfs as git_lfs, unpushed};
use crate::git_host_methods::in_background;
use crate::git_hosts::repo_host::{self, PushTarget, PushTo, PushUrls, SSH};
use crate::git_hosts::{
    GitHost, HeadBranch, HostError, HostRepo, NewPullRequest, PullRequest, PullRequestId,
    PullRequestState,
};
use crate::repo_folder::RepoFolder;
use crate::worktree_methods::{git_failed_in, git_failure_in};
use crate::worktrees::live::Target;
use crate::worktrees::stories;

const CHANGED: &str = "The worktree changed after you looked at it.";
const MERGED: &str = "The pull request was merged after you looked at it.";
const CLOSED: &str = "The pull request was closed after you looked at it.";
const PUSH_URL_CHANGED: &str = "The push URL changed after you looked at it.";
const LFS_SERVER_CHANGED: &str = "The Git LFS server changed after you looked at it.";
const NEW_SECRET: &str = "The commit has a possible secret you haven't seen.";

pub struct RepoToSend {
    pub target: Target,
    pub git: Git,
    pub title: String,
    pub commit_message: String,
    pub goes_into: Option<OpenedPullRequest>,
    pub follows_an_ended_one: bool,
    pub worktree_revision: u64,
    pub hooks: Hooks,
    pub head_before: String,
    pub push_to: PushTarget,
    pub lfs_server: LfsServer,
    pub head: HeadBranch,
    pub base: String,
    pub base_repo: HostRepo,
    pub host_type: HostType,
    pub driver: Box<dyn GitHost + Send + Sync>,
}

pub struct Sending {
    daemon: Arc<Daemon>,
    session: SessionId,
    summary: String,
    turn: Option<OwnedMutexGuard<()>>,
}

impl Drop for Sending {
    fn drop(&mut self) {
        let store = self.daemon.pull_requests();
        store.change(&self.session, Saved::stop_progress);
        store.set_sending(&self.session, false);
        drop(self.turn.take());
        self.daemon.send_ended();
    }
}

struct Committed {
    head: String,
    commits: Vec<String>,
}

pub fn start(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    turn: OwnedMutexGuard<()>,
    repos: &[Arc<RepoToSend>],
) -> Sending {
    let store = daemon.pull_requests();
    store.change(session, |saved| {
        for repo in repos {
            let repo = saved.repo_mut(&repo.target.worktree);
            repo.committed = None;
            repo.failed = None;
        }
        saved.start_progress(repos.iter().map(|repo| repo.target.worktree.as_path()));
    });
    store.set_sending(session, true);
    daemon.send_started();
    Sending {
        daemon: Arc::clone(daemon),
        session: session.clone(),
        summary: store.saved(session).summary,
        turn: Some(turn),
    }
}

pub async fn send(daemon: Arc<Daemon>, sending: Sending, repos: Vec<Arc<RepoToSend>>) {
    let session = sending.session.clone();
    if let Err((repo, failed)) = every_step(&sending, &repos).await {
        tracing::warn!(step = ?failed.step, repo = %repo.target.repo.0, "can't finish the pull requests");
        daemon.pull_requests().change(&session, |saved| {
            saved.repo_mut(&repo.target.worktree).failed = Some(failed);
        });
    }
    drop(sending);
    tell_apps(&daemon, &session).await;
}

pub async fn tell_apps(daemon: &Arc<Daemon>, session: &SessionId) -> PullRequests {
    let state = match draft::read(daemon, session).await {
        Ok(read) => read.state,
        Err(error) => {
            tracing::warn!(message = error.message, "can't read the draft again");
            daemon.pull_requests().last_told(session)
        }
    };
    daemon.pull_requests_changed(&state);
    state
}

type Failed<'a> = (&'a Arc<RepoToSend>, FailedStep);

async fn every_step<'a>(sending: &Sending, repos: &'a [Arc<RepoToSend>]) -> Result<(), Failed<'a>> {
    let mut committed = Vec::new();
    for repo in repos {
        let commit = sending.commit(repo);
        committed.push(sending.show(SendStep::Commit, repo, commit).await?);
    }
    for (repo, committed) in repos.iter().zip(&committed) {
        let push = sending.push(repo, committed);
        sending.show(SendStep::Push, repo, push).await?;
    }
    for (repo, committed) in repos.iter().zip(&committed) {
        let open = sending.open(repo, committed);
        sending.show(SendStep::Open, repo, open).await?;
    }
    let store = sending.daemon.pull_requests();
    let told = store.last_told(&sending.session);
    let opened = told.pull_requests;
    if opened.len() < 2 {
        return Ok(());
    }
    let links = Links {
        urls: opened.iter().map(|opened| opened.url.clone()).collect(),
        reason: told.draft.order_reason,
    };
    for repo in repos {
        let place = opened
            .iter()
            .position(|opened| opened.worktree == repo.target.worktree);
        if let Some(place) = place {
            let link = sending.link(repo, &opened[place], &links, place);
            sending.show(SendStep::Link, repo, link).await?;
        }
    }
    let is_in_the_run = |opened: &OpenedPullRequest| {
        let mut repos = repos.iter();
        repos.any(|repo| repo.target.worktree == opened.worktree)
    };
    for (place, opened) in opened.iter().enumerate() {
        if !is_in_the_run(opened) {
            sending.link_another(opened, &links, place).await;
        }
    }
    Ok(())
}

impl Sending {
    async fn show<'a, T>(
        &self,
        step: SendStep,
        repo: &'a Arc<RepoToSend>,
        work: impl Future<Output = Result<T, FailedStep>>,
    ) -> Result<T, Failed<'a>> {
        let store = self.daemon.pull_requests();
        let worktree = repo.target.worktree.as_path();
        store.change(&self.session, |saved| saved.start_step(worktree, step));
        let state = store.last_told(&self.session);
        self.daemon
            .notify_apps(method::PULL_REQUEST_CHANGED, &state);
        let finished = work.await.map_err(|failed| (repo, failed))?;
        store.change(&self.session, |saved| saved.finish_step(worktree, step));
        tell_apps(&self.daemon, &self.session).await;
        Ok(finished)
    }

    async fn commit(&self, repo: &Arc<RepoToSend>) -> Result<Committed, FailedStep> {
        let latest = draft::read_worktree(&self.daemon, &repo.target)
            .await
            .map_err(|error| could_not(SendStep::Commit, error.message))?;
        if latest.revision != repo.worktree_revision {
            return Err(changed(SendStep::Commit, CHANGED));
        }
        let (daemon, session) = (Arc::clone(&self.daemon), self.session.clone());
        let commit = self.in_step(SendStep::Commit, repo, move |repo| {
            let failed = |error: GitError| repo.failed(&daemon, SendStep::Commit, &error);
            let (git, worktree) = (&repo.git, repo.target.worktree.as_path());
            let head = commit::commit_all(git, worktree, &repo.commit_message, repo.hooks)
                .map_err(failed)?;
            let store = daemon.pull_requests();
            store.change(&session, |saved| {
                let saved = saved.repo_mut(worktree);
                saved.commit_message.clear();
                if repo.follows_an_ended_one {
                    saved.title = Some(repo.title.clone());
                }
            });
            let commits = unpushed::commits(git, worktree, &head).map_err(failed)?;
            let scan = Scan {
                git,
                worktree,
                repo: &repo.target.repo,
                known_values: &daemon.secret_values(),
                key: &store
                    .id_key()
                    .map_err(|error| could_not(SendStep::Commit, error.to_string()))?,
            };
            let mut found = scan.commits(&commits).map_err(failed)?;
            found.retain(|secret| !store.is_passed(&session, &secret.id));
            if !found.is_empty() {
                return Err(has_secrets(found));
            }
            Ok(Committed { head, commits })
        });
        let committed = commit.await?;
        self.daemon.pull_requests().change(&self.session, |saved| {
            saved.repo_mut(&repo.target.worktree).committed = Some(committed.head.clone());
        });
        Ok(committed)
    }

    async fn push(&self, repo: &Arc<RepoToSend>, committed: &Committed) -> Result<(), FailedStep> {
        let store = self.daemon.pull_requests();
        let worktree = &repo.target.worktree;
        let pushed = store
            .saved(&self.session)
            .repo(worktree)
            .and_then(|saved| saved.pushed.clone());
        if pushed.as_ref() == Some(&committed.head) && !repo.follows_an_ended_one {
            return Ok(());
        }
        let daemon = Arc::clone(&self.daemon);
        let (head, commits) = (committed.head.clone(), committed.commits.clone());
        self.in_step(SendStep::Push, repo, move |repo| {
            repo.push(&daemon, &head, &commits)
        })
        .await?;
        store.change(&self.session, |saved| {
            saved.repo_mut(worktree).pushed = Some(committed.head.clone());
        });
        Ok(())
    }

    async fn open(&self, repo: &Arc<RepoToSend>, committed: &Committed) -> Result<(), FailedStep> {
        let story = self
            .daemon
            .session_file(&self.session)
            .ok()
            .and_then(|file| stories::story_of(&self.daemon, &file));
        let request = NewPullRequest {
            repo: repo.base_repo.clone(),
            base: repo.base.clone(),
            head: repo.head.clone(),
            commit: committed.head.clone(),
            title: repo.title.clone(),
            body: body::text(&self.summary, story.as_ref(), &repo.target.worktree),
        };
        let store = self.daemon.pull_requests();
        let worktree = repo.target.worktree.as_path();
        let place = self
            .in_step(SendStep::Open, repo, move |repo| match &repo.goes_into {
                Some(known) => find_the_known_one(repo.driver.as_ref(), &request, known),
                None => find_or_open(repo.driver.as_ref(), &request)
                    .map(Place::opened)
                    .map_err(|error| host_failed(SendStep::Open, &error)),
            })
            .await?;
        let opened = match place {
            Place::Opened(opened) => opened,
            Place::StaysInTheKnownOne => {
                store.change(&self.session, |saved| {
                    let known = saved.repo_mut(worktree).pull_request.as_mut();
                    if let Some(known) = known {
                        known.commit.clone_from(&committed.head);
                    }
                });
                return Ok(());
            }
            Place::Ended(ended) => {
                let how = ended.how;
                let has_the_work = ended.last_commit == committed.head;
                store.change(&self.session, |saved| {
                    let saved = saved.repo_mut(worktree);
                    saved.ended = Some(ended);
                    if !repo.commit_message.is_empty() {
                        saved.title = Some(draft::first_line(&repo.commit_message));
                    }
                });
                if has_the_work {
                    return Ok(());
                }
                return Err(ended_during_the_push(how));
            }
        };
        let opened = OpenedPullRequest {
            worktree: repo.target.worktree.clone(),
            repo: repo.target.repo.clone(),
            project: opened.id.repo.path,
            host_type: repo.host_type,
            number: opened.id.number,
            url: opened.url,
            title: opened.title,
            base: opened.base,
            branch: opened.branch,
            commit: committed.head.clone(),
        };
        store.change(&self.session, |saved| {
            let saved = saved.repo_mut(worktree);
            saved.pull_request = Some(opened);
            saved.ended = None;
            saved.keeps_worktree = false;
        });
        Ok(())
    }

    async fn link(
        &self,
        repo: &Arc<RepoToSend>,
        opened: &OpenedPullRequest,
        links: &Links,
        place: usize,
    ) -> Result<(), FailedStep> {
        let store = self.daemon.pull_requests();
        let worktree = repo.target.worktree.as_path();
        let saved = store.saved(&self.session);
        if saved
            .repo(worktree)
            .is_some_and(|saved| saved.linked == links.urls)
        {
            return Ok(());
        }
        let (url, to_link) = (opened.url.clone(), links.clone());
        self.in_step(SendStep::Link, repo, move |repo| {
            let id = id_of(&url, SendStep::Link)?;
            link(repo.driver.as_ref(), &id, &to_link, place)
                .map_err(|error| host_failed(SendStep::Link, &error))
        })
        .await?;
        store.change(&self.session, |saved| {
            saved.repo_mut(worktree).linked.clone_from(&links.urls);
        });
        Ok(())
    }

    async fn link_another(&self, opened: &OpenedPullRequest, links: &Links, place: usize) {
        let store = self.daemon.pull_requests();
        let worktree = opened.worktree.as_path();
        let saved = store.saved(&self.session);
        let has_old_links = |repo: &SavedRepo| !repo.left_out && repo.linked != links.urls;
        if !saved.repo(worktree).is_some_and(has_old_links) {
            return;
        }
        let daemon = Arc::clone(&self.daemon);
        let folder =
            RepoFolder::of_worktree(daemon, opened.repo.clone(), worktree.to_path_buf()).await;
        let (host_type, id) = (opened.host_type, PullRequestId::from_url(&opened.url));
        let to_link = links.clone();
        let linked = in_background(move || {
            let linked = folder.driver(host_type).zip(id);
            Ok(linked.map(|(driver, id)| link(driver.as_ref(), &id, &to_link, place)))
        });
        match linked.await {
            Ok(Some(Ok(()))) => store.change(&self.session, |saved| {
                saved.repo_mut(worktree).linked.clone_from(&links.urls);
            }),
            Ok(Some(Err(error))) => {
                tracing::warn!(%error, "can't change the links of a pull request with nothing new");
            }
            _ => tracing::warn!("can't reach the host of a pull request with nothing new"),
        }
    }

    async fn in_step<T: Send + 'static>(
        &self,
        step: SendStep,
        repo: &Arc<RepoToSend>,
        work: impl FnOnce(&RepoToSend) -> Result<T, FailedStep> + Send + 'static,
    ) -> Result<T, FailedStep> {
        let repo = Arc::clone(repo);
        tokio::task::spawn_blocking(move || work(&repo))
            .await
            .unwrap_or_else(|error| Err(could_not(step, error.to_string())))
    }
}

impl RepoToSend {
    pub fn git_failed(&self, daemon: &Daemon, error: &GitError) -> RpcError {
        git_failed_in(daemon, &self.target.repo, error)
    }

    fn failed(&self, daemon: &Daemon, step: SendStep, error: &GitError) -> FailedStep {
        let failure = git_failure_in(daemon, &self.target.repo, error);
        FailedStep {
            command: failure.command,
            exit: failure.exit,
            ..could_not(step, failure.output)
        }
    }

    fn push_change(&self, daemon: &Daemon) -> Result<Option<PushChange>, GitError> {
        let worktree = self.target.worktree.as_path();
        let names = repo_host::names(&self.git, worktree)?;
        let urls = PushUrls::read(&self.git, worktree, &names)?;
        if urls.push_to(SSH.as_ref()) == PushTo::One(self.push_to.clone()) {
            return Ok(None);
        }
        let known_values = daemon.secret_values();
        let places = urls.places(SSH.as_ref());
        Ok(Some(PushChange {
            place: PushPlace::PushUrl,
            you_saw: Some(self.push_to.repo.to_string()),
            now: places
                .iter()
                .map(|place| tako_redact::redact(place, &known_values))
                .collect(),
        }))
    }

    fn lfs_change(
        &self,
        daemon: &Daemon,
        commits: &[String],
    ) -> Result<Option<PushChange>, GitError> {
        let pushed = Pushed {
            to: &self.push_to,
            commits,
            to_commit: &[],
        };
        let worktree = self.target.worktree.as_path();
        let server = lfs::server(&self.git, worktree, &pushed, &daemon.secret_values())?;
        if server == self.lfs_server {
            return Ok(None);
        }
        Ok(Some(PushChange {
            place: PushPlace::LfsServer,
            you_saw: lfs::place(&self.lfs_server, &self.push_to),
            now: lfs::place(&server, &self.push_to).into_iter().collect(),
        }))
    }

    fn push(&self, daemon: &Daemon, head: &str, commits: &[String]) -> Result<(), FailedStep> {
        let worktree = self.target.worktree.as_path();
        let failed = |error: GitError| self.failed(daemon, SendStep::Push, &error);
        if let Some(change) = self.push_change(daemon).map_err(failed)? {
            return Err(FailedStep {
                push_change: Some(Box::new(change)),
                ..changed(SendStep::Push, PUSH_URL_CHANGED)
            });
        }
        if let Some(change) = self.lfs_change(daemon, commits).map_err(failed)? {
            return Err(FailedStep {
                push_change: Some(Box::new(change)),
                ..changed(SendStep::Push, LFS_SERVER_CHANGED)
            });
        }
        let sends_lfs_files = self.hooks == Hooks::Off
            && unpushed::has_lfs_files(&self.git, worktree, commits).map_err(failed)?;
        if sends_lfs_files {
            git_lfs::push(&self.git, worktree, &self.push_to.remote, &self.head.branch)
                .map_err(failed)?;
        }
        let what = Push {
            remote: &self.push_to.remote,
            commit: head,
            branch: &self.head.branch,
        };
        push::push(&self.git, worktree, &what, self.hooks).map_err(|error| match error {
            PushError::Git(error) => failed(error),
            PushError::Rejected {
                command,
                exit,
                output,
            } => FailedStep {
                reason: FailedStepReason::Rejected,
                command: Some(command),
                exit,
                ..could_not(SendStep::Push, output)
            },
        })
    }
}

enum Place {
    Opened(Box<PullRequest>),
    StaysInTheKnownOne,
    Ended(Ended),
}

impl Place {
    fn opened(pull_request: PullRequest) -> Self {
        Place::Opened(Box::new(pull_request))
    }
}

fn find_or_open(driver: &dyn GitHost, request: &NewPullRequest) -> Result<PullRequest, HostError> {
    match driver.find(&request.repo, &request.head)? {
        Some(open) => Ok(open),
        None => driver.open(request),
    }
}

fn find_the_known_one(
    driver: &dyn GitHost,
    request: &NewPullRequest,
    known: &OpenedPullRequest,
) -> Result<Place, FailedStep> {
    match driver.find(&request.repo, &request.head) {
        Ok(Some(open)) => return Ok(Place::opened(open)),
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(%error, "can't look for a pull request tako knows");
            return Ok(Place::StaysInTheKnownOne);
        }
    }
    let failed = |error: HostError| host_failed(SendStep::Open, &error);
    let id = id_of(&known.url, SendStep::Open)?;
    let Some(now) = ended::read(driver, &id).map_err(failed)? else {
        return Ok(Place::StaysInTheKnownOne);
    };
    Ok(match Ended::of(&now) {
        None => Place::StaysInTheKnownOne,
        Some(ended) if ended.how == PullRequestEnd::Closed => Place::Ended(Ended {
            last_commit: known.commit.clone(),
            ..ended
        }),
        Some(ended) => Place::Ended(ended),
    })
}

fn id_of(url: &str, step: SendStep) -> Result<PullRequestId, FailedStep> {
    PullRequestId::from_url(url).ok_or_else(|| {
        let output = format!("tako can't read the pull request's URL: {url}");
        could_not(step, output)
    })
}

fn link(
    driver: &dyn GitHost,
    id: &PullRequestId,
    links: &Links,
    place: usize,
) -> Result<(), HostError> {
    let not_merged = |found: &PullRequest| found.state != PullRequestState::Merged;
    let Some(pull_request) = ended::read(driver, id)?.filter(not_merged) else {
        return Ok(());
    };
    let text = pull_request.body.exact_to_send_back();
    let linked = with_links(text, links, place);
    if linked == text {
        return Ok(());
    }
    driver.set_body(id, &linked)
}

fn has_secrets(mut secrets: Vec<PossibleSecret>) -> FailedStep {
    let more_secrets = keep_the_first(&mut secrets);
    FailedStep {
        reason: FailedStepReason::Secret,
        secrets,
        more_secrets,
        ..could_not(SendStep::Commit, NEW_SECRET.to_string())
    }
}

fn changed(step: SendStep, output: &str) -> FailedStep {
    FailedStep {
        reason: FailedStepReason::Changed,
        ..could_not(step, output.to_string())
    }
}

fn ended_during_the_push(how: PullRequestEnd) -> FailedStep {
    let (reason, output) = match how {
        PullRequestEnd::Merged => (FailedStepReason::Merged, MERGED),
        PullRequestEnd::Closed => (FailedStepReason::Closed, CLOSED),
    };
    FailedStep {
        reason,
        ..could_not(SendStep::Open, output.to_string())
    }
}

fn could_not(step: SendStep, output: String) -> FailedStep {
    FailedStep {
        step,
        reason: FailedStepReason::Command,
        command: None,
        exit: None,
        output,
        secrets: Vec::new(),
        more_secrets: 0,
        push_change: None,
    }
}

fn host_failed(step: SendStep, error: &HostError) -> FailedStep {
    let (command, exit) = match error {
        HostError::Failed { command, exit, .. } => (command, *exit),
        HostError::Io { command, .. }
        | HostError::TooSlow { command, .. }
        | HostError::Unreadable { command } => (command, None),
    };
    FailedStep {
        command: Some(command.clone()),
        exit,
        ..could_not(step, error.to_string())
    }
}
