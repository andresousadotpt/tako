use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::arm::ArmId;

use super::agent_session::AgentSessionId;
use super::runner::ArmSpec;
use super::temp;
use crate::daemon::Daemon;
use crate::sessions::file::ArmRecord;
use crate::trust_methods;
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
    Load(AgentSessionId),
    LoadOrReplace(AgentSessionId),
    Replace,
}

impl OldAgentSession {
    pub fn of(saved: Option<&str>, has_failed: bool) -> OldAgentSession {
        let Some(saved) = saved else {
            return OldAgentSession::None;
        };
        match AgentSessionId::parse(saved) {
            Some(id) if has_failed => OldAgentSession::LoadOrReplace(id),
            Some(id) => OldAgentSession::Load(id),
            None => OldAgentSession::Replace,
        }
    }
}

impl Workplace {
    pub fn worktree(&self) -> &Path {
        match self {
            Workplace::Create(new) => &new.worktree,
            Workplace::Join(worktree) | Workplace::Restore { worktree, .. } => &worktree.worktree,
        }
    }
}

pub async fn prepare(daemon: &Arc<Daemon>, spec: &ArmSpec) -> Result<PathBuf, String> {
    let worktree = find_worktree(daemon, spec).await;
    match &spec.workplace {
        Workplace::Create(_) => keep_in_session(daemon, spec, worktree.as_ref().ok()),
        Workplace::Join(joined) => keep_in_session(daemon, spec, Some(joined)),
        Workplace::Restore { .. } => {}
    }
    worktree.map(|worktree| worktree.worktree)
}

async fn find_worktree(daemon: &Arc<Daemon>, spec: &ArmSpec) -> Result<Worktree, String> {
    temp::create(&spec.temp)
        .map_err(|error| format!("Can't create the arm's temp folder: {error}."))?;
    match &spec.workplace {
        Workplace::Create(new) => {
            let worktree = create_worktree(daemon, new).await?;
            trust_methods::arm::remember_new_worktree(daemon, &spec.session, &worktree.worktree)
                .await;
            Ok(worktree)
        }
        Workplace::Join(worktree) | Workplace::Restore { worktree, .. } => Ok(worktree.clone()),
    }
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

fn keep_in_session(daemon: &Daemon, spec: &ArmSpec, worktree: Option<&Worktree>) {
    let record = new_record(daemon, spec, worktree);
    daemon.change_session(&spec.session, |file| match file.arm_mut(&spec.arm) {
        Some(known) => {
            known.worktree = record.worktree;
            known.merged_at = None;
        }
        None => file.arms.push(record),
    });
}

fn new_record(daemon: &Daemon, spec: &ArmSpec, worktree: Option<&Worktree>) -> ArmRecord {
    ArmRecord {
        arm: spec.arm.clone(),
        agent: spec.agent.clone(),
        agent_session: None,
        repo: spec.repo.clone(),
        worktree: worktree.cloned(),
        merged_at: None,
        context: None,
        queue: daemon.arms().queue_of(&spec.arm).unwrap_or_default(),
        model: spec.model.resolved.clone(),
        failure: None,
        attached: None,
    }
}

pub fn remember_agent_session(daemon: &Daemon, arm: &ArmId, session: &AgentSessionId) {
    let id = session.as_str().to_string();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> AgentSessionId {
        AgentSessionId::parse(text).unwrap()
    }

    #[test]
    fn an_arm_loads_its_agent_session_and_a_failed_one_may_replace_it() {
        let saved = Some("0199a2f4");
        let load = OldAgentSession::Load(id("0199a2f4"));
        assert_eq!(OldAgentSession::of(saved, false), load);
        let load_or_replace = OldAgentSession::LoadOrReplace(id("0199a2f4"));
        assert_eq!(OldAgentSession::of(saved, true), load_or_replace);
        assert_eq!(OldAgentSession::of(None, true), OldAgentSession::None);
    }

    #[test]
    fn an_agent_session_whose_id_breaks_the_rule_is_replaced() {
        for has_failed in [false, true] {
            let old = OldAgentSession::of(Some("not an id"), has_failed);
            assert_eq!(old, OldAgentSession::Replace);
        }
    }
}
