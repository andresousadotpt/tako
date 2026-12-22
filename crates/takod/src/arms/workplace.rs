use std::path::{Path, PathBuf};

use agent_client_protocol::v1::schema::SessionId;
use tako_protocol::arm::ArmId;

use super::runner::ArmSpec;
use super::temp;
use crate::daemon::Daemon;
use crate::sessions::file::ArmRecord;
use crate::worktrees::{self, NewWorktree, Worktree};

pub enum Workplace {
    Create(NewWorktree),
    Join(Worktree),
    Restore {
        worktree: Worktree,
        agent_session: OldAgentSession,
        context: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OldAgentSession {
    None,
    Load(String),
    LoadOrReplace(String),
}

impl Workplace {
    pub fn worktree(&self) -> &Path {
        match self {
            Workplace::Create(new) => &new.worktree,
            Workplace::Join(worktree) | Workplace::Restore { worktree, .. } => &worktree.worktree,
        }
    }
}

pub async fn prepare(daemon: &Daemon, spec: &ArmSpec) -> Result<PathBuf, String> {
    temp::create(&spec.temp)
        .map_err(|error| format!("Can't create the arm's temp folder: {error}."))?;
    let worktree = match &spec.workplace {
        Workplace::Create(new) => create_worktree(daemon, new).await?,
        Workplace::Join(worktree) => worktree.clone(),
        Workplace::Restore { worktree, .. } => return Ok(worktree.worktree.clone()),
    };
    add_to_session(daemon, spec, &worktree);
    Ok(worktree.worktree)
}

async fn create_worktree(daemon: &Daemon, new: &NewWorktree) -> Result<Worktree, String> {
    let git = daemon.git().await;
    let new = new.clone();
    let created = tokio::task::spawn_blocking(move || worktrees::create(&git, &new)).await;
    let message = match created {
        Ok(Ok(worktree)) => return Ok(worktree),
        Ok(Err(error)) => error.to_string(),
        Err(error) => error.to_string(),
    };
    Err(format!("Can't create the worktree: {message}"))
}

fn add_to_session(daemon: &Daemon, spec: &ArmSpec, worktree: &Worktree) {
    let record = ArmRecord {
        arm: spec.arm.clone(),
        agent: spec.agent.clone(),
        agent_session: None,
        repo: spec.repo.clone(),
        worktree: worktree.worktree.clone(),
        branch: worktree.branch.clone(),
        base: worktree.base.clone(),
        context: None,
        queue: daemon.arms().queue_of(&spec.arm).unwrap_or_default(),
        model: spec.model.resolved.clone(),
        failure: None,
    };
    daemon.change_session(&spec.session, |file| file.arms.push(record));
}

pub fn remember_agent_session(daemon: &Daemon, arm: &ArmId, session: &SessionId) {
    let id = session.0.to_string();
    daemon.change_arm_record(arm, |record| record.agent_session = Some(id));
}

pub fn remember_context(daemon: &Daemon, arm: &ArmId, context: String) {
    daemon.change_arm_record(arm, |record| record.context = Some(context));
}

pub fn forget_agent_session(daemon: &Daemon, arm: &ArmId) {
    daemon.change_arm_record(arm, |record| {
        record.agent_session = None;
        record.queue.clear();
    });
}
