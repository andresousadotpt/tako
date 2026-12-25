mod answer;
mod prompt;
mod reader;
mod run;

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tako_protocol::RpcError;
use tako_protocol::agent::PermissionMode;
use tako_protocol::pull_request::{CantOpenReason, DraftRepo, Finding, PullRequests};
use tako_protocol::types::SessionId;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::draft::{self, RepoRead};
use super::open::{refuse_an_arm_in_a_turn, refused};
use crate::daemon::Daemon;
use crate::sessions::file::SessionFile;
use crate::worktrees::live;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCheck {
    pub summary: String,
    pub files: Vec<CheckedFiles>,
    pub findings: Vec<Finding>,
    #[serde(default)]
    pub order: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckedFiles {
    pub worktree: PathBuf,
    pub digest: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub cant_check: Option<String>,
    pub files_changed: bool,
}

pub struct Running {
    pub run: u64,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Running {
    async fn stop(self) {
        let _ = self.stop.send(());
        let _ = self.task.await;
    }
}

impl SavedCheck {
    pub fn reason_for(&self, repos: &[DraftRepo]) -> Option<String> {
        let now = repos.iter().map(|repo| &repo.worktree);
        let is_its_order = repos.len() > 1 && now.eq(&self.order);
        self.order_reason.clone().filter(|_| is_its_order)
    }

    fn is_about(&self, files: &[CheckedFiles]) -> bool {
        files.iter().all(|files| self.files.contains(files))
    }
}

pub async fn facts(
    daemon: &Daemon,
    file: &SessionFile,
    saved: Option<&SavedCheck>,
    repos: &[RepoRead],
) -> Facts {
    let files_changed = match saved {
        Some(saved) => !saved.is_about(&files_now(daemon, repos).await),
        None => false,
    };
    Facts {
        cant_check: agent_with_no_read_only_mode(daemon, file),
        files_changed,
    }
}

async fn files_now(daemon: &Daemon, repos: &[RepoRead]) -> Vec<CheckedFiles> {
    let mut files = Vec::new();
    for repo in repos.iter().filter(|repo| repo.row.included) {
        let worktree = repo.target.worktree.clone();
        if let Some(digest) = live::files_digest(daemon, &repo.target).await {
            files.push(CheckedFiles { worktree, digest });
        }
    }
    files
}

fn agent_with_no_read_only_mode(daemon: &Daemon, file: &SessionFile) -> Option<String> {
    let agent = &file.arms.first()?.agent;
    let modes = daemon.agents().modes(agent);
    let has_one = modes.is_some_and(|modes| modes.value(PermissionMode::ReadOnly).is_some());
    (!has_one).then(|| daemon.agents().shown_name(agent))
}

pub async fn start(daemon: &Arc<Daemon>, session: &SessionId) -> Result<PullRequests, RpcError> {
    daemon.refuse_new_work()?;
    let file = daemon.session_file(session)?;
    let read = draft::read(daemon, session).await?;
    if read.state.sending || read.state.check.is_running {
        return Ok(read.state);
    }
    if read.state.draft.has_no_summary() {
        return Err(refused(CantOpenReason::NoSummary, None));
    }
    if read.state.check.cant_check.is_some() {
        return Err(RpcError::mode_not_offered(PermissionMode::ReadOnly));
    }
    refuse_an_arm_in_a_turn(daemon, session)?;
    let mut repos = read.repos;
    repos.retain(|repo| repo.row.included);
    if repos.is_empty() {
        return Err(refused(CantOpenReason::NoRepo, None));
    }
    let job = run::Job {
        spec: run::spec(daemon, &file, &repos).await?,
        files: files_now(daemon, &repos).await,
        summary: read.state.draft.summary,
        targets: repos.into_iter().map(|repo| repo.target).collect(),
    };
    let store = daemon.pull_requests();
    store.start_check(session, |run| {
        let (stop, stopped) = oneshot::channel();
        let work = run::run(Arc::clone(daemon), session.clone(), run, job, stopped);
        Running {
            run,
            stop,
            task: tokio::spawn(work),
        }
    });
    Ok(store.last_told(session))
}

pub async fn stop(daemon: &Daemon, session: &SessionId) {
    if let Some(running) = daemon.pull_requests().take_check(session) {
        running.stop().await;
    }
}

pub async fn stop_all(daemon: &Daemon) {
    let running = daemon.pull_requests().take_every_check();
    futures::future::join_all(running.into_iter().map(Running::stop)).await;
}
