use std::path::Path;
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::arm::{ArmId, ArmPromptParams};
use tako_protocol::code;
use tako_protocol::types::{Empty, NotFoundData};

use crate::arm_methods::{self, Placement};
use crate::arms;
use crate::arms::failure::{Failing, Failure};
use crate::arms::runner;
use crate::arms::workplace::{OldAgentSession, Workplace};
use crate::attach_methods::arm_record;
use crate::daemon::Daemon;
use crate::daemon::arm_records::{Claim, Wanted};
use crate::params::field;
use crate::session_methods::{Identified, identify_folders};
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::trust_methods;

pub const WORKTREE: &str = "worktree";

pub enum Revived {
    Now(Option<Value>),
    Taken,
}

pub async fn start_again(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let arm: ArmId = field(params.as_ref(), "arm")?;
    if daemon.arms().is_running(&arm) {
        return Ok(Empty {});
    }
    daemon.refuse_new_work()?;
    revive_from_file(&daemon, &arm, None).await?;
    Ok(Empty {})
}

pub async fn prompt_an_ended_arm(
    daemon: &Arc<Daemon>,
    params: &ArmPromptParams,
) -> Result<Revived, RpcError> {
    if is_live(daemon, &params.arm) {
        return Ok(Revived::Taken);
    }
    revive_from_file(daemon, &params.arm, Some(&params.prompt)).await
}

pub async fn bring_back(daemon: &Arc<Daemon>, arm: &ArmId) {
    if is_live(daemon, arm) {
        return;
    }
    let Ok((file, record)) = arm_record(daemon, arm) else {
        return;
    };
    if record.agent_session.is_none() || record.failure.is_some() {
        return;
    }
    let identified = identify_folders(daemon, file.folders.clone()).await;
    restore_arm(daemon, &file, &record, &identified).await;
}

pub async fn restore_queued_arms(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    identified: &Identified,
) {
    let queued = file.arms.iter().filter(|record| {
        record.agent_session.is_some()
            && record.failure.is_none()
            && !record.queue.is_empty()
            && !is_live(daemon, &record.arm)
    });
    for record in queued {
        restore_arm(daemon, file, record, identified).await;
    }
}

fn is_live(daemon: &Daemon, arm: &ArmId) -> bool {
    daemon.arms().is_running(arm) || daemon.arms().is_attached(arm)
}

async fn restore_arm(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    record: &ArmRecord,
    identified: &Identified,
) {
    if let Err(error) = revive(daemon, file, record, identified, None).await {
        let failing = Failing {
            arm: &record.arm,
            agent: &record.agent,
            shown_name: &daemon.agents().shown_name(&record.agent),
            process: None,
        };
        failing.arm_didnt_come_back(daemon, &Failure::from(error));
    }
}

async fn revive(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    record: &ArmRecord,
    identified: &Identified,
    new_prompt: Option<&str>,
) -> Result<Revived, RpcError> {
    let agent_session = old_agent_session(record)?;
    refuse_a_missing_worktree(&record.worktree)?;
    trust_methods::check_unchecked(daemon, identified).await;
    let plan = arm_methods::plan(daemon, &record.agent).await?;
    let plan = trust_methods::fit_plan(daemon, &file.folders, &record.agent, plan);
    let wanted = Wanted { record, new_prompt };
    let won = match daemon.claim_arm(&wanted)? {
        Claim::Won(won) => *won,
        Claim::Taken => return Ok(Revived::Taken),
    };
    let placement = Placement {
        repo: won.record.repo.clone(),
        workplace: Workplace::Restore {
            worktree: won.record.worktree(),
            agent_session,
            context: won.record.context.clone(),
        },
        additional_directories: arm_methods::other_folders(identified, &won.record.repo),
    };
    let spec = arm_methods::arm_spec(
        daemon,
        &won.file,
        &won.record.arm,
        &won.record.agent,
        placement,
        plan,
        won.record.model.clone(),
    );
    tokio::spawn(runner::run(Arc::clone(daemon), spec, won.commands));
    Ok(Revived::Now(won.shown_prompt))
}

async fn revive_from_file(
    daemon: &Arc<Daemon>,
    arm: &ArmId,
    new_prompt: Option<&str>,
) -> Result<Revived, RpcError> {
    let (file, record) = arm_record(daemon, arm)?;
    let identified = identify_folders(daemon, file.folders.clone()).await;
    revive(daemon, &file, &record, &identified, new_prompt).await
}

fn old_agent_session(record: &ArmRecord) -> Result<OldAgentSession, RpcError> {
    let has_failed = record.failure.is_some();
    match &record.agent_session {
        Some(id) if has_failed => Ok(OldAgentSession::LoadOrReplace(id.clone())),
        Some(id) => Ok(OldAgentSession::Load(id.clone())),
        None if has_failed => Ok(OldAgentSession::None),
        None => Err(arms::arm_not_found(&record.arm)),
    }
}

fn refuse_a_missing_worktree(worktree: &Path) -> Result<(), RpcError> {
    if worktree.is_dir() {
        return Ok(());
    }
    let missing = NotFoundData {
        kind: WORKTREE.to_string(),
        id: worktree.display().to_string(),
    };
    Err(RpcError::new(code::NOT_FOUND, "The worktree is gone.").with_data(missing))
}
