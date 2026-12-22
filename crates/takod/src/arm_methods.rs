use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tako_protocol::arm::{
    AgentNotReadyData, ArmHistoryResult, ArmId, ArmParams, ArmPromptParams, ArmStartParams,
    ArmStartResult, ArmUpdate, SessionStopParams, SessionStopResult,
};
use tako_protocol::permission::{
    PermissionAnswerParams, PermissionListParams, PermissionListResult,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::Empty;
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, method};
use tokio::sync::oneshot;
use tokio::time::timeout;

use crate::agents::delivery;
use crate::agents::start::StartPlan;
use crate::arms::failure::{Failing, Failure};
use crate::arms::model::ModelPlan;
use crate::arms::queued::QueuedPrompt;
use crate::arms::runner::{self, ArmSpec};
use crate::arms::workplace::{self, Workplace};
use crate::arms::{self, Command, Commands, StopKind};
use crate::attach_methods;
use crate::daemon::Daemon;
use crate::model_settings::{self, Resolved};
use crate::params::field;
use crate::session_methods::{Identified, identify_folders};
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::trust_methods;
use crate::worktrees::{NewWorktree, Worktree};

pub const STOP_EVERY_ARM_LIMIT: Duration = Duration::from_secs(10);

struct Placement {
    repo: RepoId,
    workplace: Workplace,
    additional_directories: Vec<PathBuf>,
}

struct Target {
    repo: RepoId,
    folder: PathBuf,
    joins: Option<Worktree>,
    additional_directories: Vec<PathBuf>,
}

pub async fn start(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ArmStartResult, RpcError> {
    let params = ArmStartParams {
        session: field(params.as_ref(), "session")?,
        repo: field(params.as_ref(), "repo")?,
        agent: field(params.as_ref(), "agent")?,
        prompt: field(params.as_ref(), "prompt")?,
        worktree_of: field(params.as_ref(), "worktree_of")?,
        model: field(params.as_ref(), "model")?,
    };
    daemon.refuse_new_work()?;
    let folders = daemon.session_folders(&params.session)?;
    let identified = identify_folders(&daemon, folders).await;
    daemon.add_repos(&params.session, &identified);
    let file = daemon.session_file(&params.session)?;
    let target = target(&file, &params, &identified)?;
    let model = model_settings::for_arm(
        &params.agent,
        params.model.clone(),
        file.model.clone(),
        model_settings::your_default(&daemon),
        |agent| daemon.agents().shown_name(agent),
    )?;
    let plan = plan(&daemon, &params.agent).await?;
    let plan = trust_methods::fit_plan(&daemon, &file.folders, &params.agent, plan);
    daemon.session_file(&params.session)?;
    let (arm, commands) = daemon
        .arms()
        .add(&params.session, &target.repo, &params.agent);
    let workplace = match target.joins {
        Some(worktree) => Workplace::Join(worktree),
        None => Workplace::Create(NewWorktree::for_arm(
            &daemon.config().home,
            &target.folder,
            &target.repo,
            &params.session,
            &arm,
        )),
    };
    let placement = Placement {
        repo: target.repo,
        workplace,
        additional_directories: target.additional_directories,
    };
    let spec = arm_spec(&daemon, &file, &arm, &params.agent, placement, plan, model);
    arms::submit_yours(&daemon, &arm, params.prompt)?;
    daemon.forget_first_message(&params.session);
    tokio::spawn(runner::run(Arc::clone(&daemon), spec, commands));
    Ok(ArmStartResult { arm })
}

fn target(
    file: &SessionFile,
    params: &ArmStartParams,
    identified: &Identified,
) -> Result<Target, RpcError> {
    let (repo, joins) = match &params.worktree_of {
        Some(other) => {
            let record = file
                .arm(other)
                .ok_or_else(|| RpcError::not_found("arm", &other.0))?;
            (record.repo.clone(), Some(record.worktree()))
        }
        None => (chosen_repo(params.repo.as_ref(), identified)?, None),
    };
    let folder = file
        .folder_of(&repo)
        .map(PathBuf::from)
        .ok_or_else(|| RpcError::invalid_params("repo"))?;
    Ok(Target {
        additional_directories: other_folders(identified, &repo),
        repo,
        folder,
        joins,
    })
}

fn chosen_repo(asked: Option<&RepoId>, identified: &Identified) -> Result<RepoId, RpcError> {
    let found = match asked {
        Some(asked) => identified
            .iter()
            .find_map(|(_, repo)| repo.as_ref().filter(|repo| *repo == asked)),
        None => identified.first().and_then(|(_, repo)| repo.as_ref()),
    };
    found
        .cloned()
        .ok_or_else(|| RpcError::invalid_params("repo"))
}

fn other_folders(identified: &Identified, repo: &RepoId) -> Vec<PathBuf> {
    identified
        .iter()
        .filter(|(_, folder_repo)| folder_repo.as_ref() != Some(repo))
        .map(|(folder, _)| folder.clone())
        .collect()
}

fn arm_spec(
    daemon: &Daemon,
    file: &SessionFile,
    arm: &ArmId,
    agent: &str,
    placement: Placement,
    plan: StartPlan,
    model: Option<Resolved>,
) -> ArmSpec {
    let profile = daemon.agents().profile(agent);
    ArmSpec {
        arm: arm.clone(),
        session: file.session.clone(),
        agent: agent.to_string(),
        shown_name: daemon.agents().shown_name(agent),
        repo: placement.repo,
        turn_lock: daemon.arms().turn_lock(placement.workplace.worktree()),
        workplace: placement.workplace,
        additional_directories: placement.additional_directories,
        mode: file.mode,
        modes: daemon.agents().modes(agent),
        requests: profile
            .as_ref()
            .and_then(|profile| profile.requests.clone()),
        deny: profile.and_then(|profile| profile.deny),
        model: ModelPlan {
            resolved: model,
            profile_models: daemon.agents().models(agent),
        },
        plan,
        temp: daemon.config().arm_temp.join(&arm.0),
    }
}

pub async fn restore_queued_arms(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    identified: &Identified,
) {
    let queued = file.arms.iter().filter(|record| {
        record.agent_session.is_some() && !record.queue.is_empty() && !is_live(daemon, &record.arm)
    });
    for record in queued {
        restore_arm(daemon, file, record, identified).await;
    }
}

fn is_live(daemon: &Daemon, arm: &ArmId) -> bool {
    daemon.arms().is_running(arm) || daemon.arms().is_attached(arm)
}

pub async fn restore_arm(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    record: &ArmRecord,
    identified: &Identified,
) {
    let Some(agent_session) = record.agent_session.clone() else {
        return;
    };
    trust_methods::check_unchecked(daemon, identified).await;
    let plan = match plan(daemon, &record.agent).await {
        Ok(plan) => trust_methods::fit_plan(daemon, &file.folders, &record.agent, plan),
        Err(error) => return not_restored(daemon, record, error),
    };
    if daemon.session_file(&file.session).is_err() {
        return;
    }
    let Some(commands) =
        daemon
            .arms()
            .add_restored(&file.session, &record.repo, &record.agent, &record.arm)
    else {
        return;
    };
    daemon.forget_failure(&record.arm);
    let placement = Placement {
        repo: record.repo.clone(),
        workplace: Workplace::Restore {
            worktree: record.worktree(),
            agent_session,
            context: record.context.clone(),
            resent: resent(&record.queue),
        },
        additional_directories: other_folders(identified, &record.repo),
    };
    let spec = arm_spec(
        daemon,
        file,
        &record.arm,
        &record.agent,
        placement,
        plan,
        record.model.clone(),
    );
    run_restored(daemon, spec, commands, &record.queue);
}

fn resent(queue: &[QueuedPrompt]) -> Option<String> {
    queue.iter().find_map(|prompt| match prompt {
        QueuedPrompt::Resend { resend } => Some(resend.clone()),
        QueuedPrompt::Yours(_) | QueuedPrompt::Tako { .. } => None,
    })
}

fn run_restored(daemon: &Arc<Daemon>, spec: ArmSpec, commands: Commands, queue: &[QueuedPrompt]) {
    let arm = spec.arm.clone();
    tokio::spawn(runner::run(Arc::clone(daemon), spec, commands));
    for prompt in queue {
        let _ = arms::submit_saved(daemon, &arm, prompt.clone());
    }
}

fn not_restored(daemon: &Arc<Daemon>, record: &ArmRecord, error: RpcError) {
    let failing = Failing {
        arm: &record.arm,
        agent: &record.agent,
        shown_name: &daemon.agents().shown_name(&record.agent),
        process: None,
    };
    failing.arm_failed(daemon, &Failure::from(error));
}

pub async fn plan(daemon: &Arc<Daemon>, agent: &str) -> Result<StartPlan, RpcError> {
    let env = daemon.agents().env().await;
    let planner = Arc::clone(daemon);
    let name = agent.to_string();
    let planned = tokio::task::spawn_blocking(move || planner.agents().start_plan(&name, &env))
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?;
    planned
        .map(|plan| with_own_sandbox(daemon, agent, plan))
        .map_err(|not_ready| {
            RpcError::agent_not_ready(AgentNotReadyData {
                agent: agent.to_string(),
                state: not_ready.state,
                reason: not_ready.reason,
            })
        })
}

fn with_own_sandbox(daemon: &Daemon, agent: &str, plan: StartPlan) -> StartPlan {
    let on = daemon
        .agents()
        .profile(agent)
        .and_then(|profile| profile.sandbox)
        .and_then(|sandbox| sandbox.on);
    match on {
        Some(on) => delivery::apply(plan, &on),
        None => plan,
    }
}

pub async fn prompt(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = ArmPromptParams {
        arm: field(params.as_ref(), "arm")?,
        prompt: field(params.as_ref(), "prompt")?,
    };
    attach_methods::bring_back(&daemon, &params.arm).await;
    let update = arms::submit_yours(&daemon, &params.arm, params.prompt)?;
    let update = ArmUpdate {
        arm: params.arm,
        update,
    };
    daemon.notify_apps(method::ARM_UPDATE, update);
    Ok(Empty {})
}

pub fn cancel(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = ArmParams {
        arm: field(params, "arm")?,
    };
    daemon.arms().send(&params.arm, Command::Cancel)?;
    Ok(Empty {})
}

pub async fn history(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<ArmHistoryResult, RpcError> {
    let params = ArmParams {
        arm: field(params.as_ref(), "arm")?,
    };
    attach_methods::bring_back(&daemon, &params.arm).await;
    let updates = daemon.arms().history(&params.arm)?;
    Ok(ArmHistoryResult { updates })
}

pub async fn stop(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = ArmParams {
        arm: field(params.as_ref(), "arm")?,
    };
    match stop_arm(&daemon, &params.arm, StopKind::Arm).await {
        Err(error) if !stop_failed_arm(&daemon, &params.arm) => Err(error),
        Ok(()) | Err(_) => Ok(Empty {}),
    }
}

fn stop_failed_arm(daemon: &Daemon, arm: &ArmId) -> bool {
    let has_failed =
        attach_methods::arm_record(daemon, arm).is_ok_and(|(_, record)| record.failure.is_some());
    if has_failed {
        workplace::forget_agent_session(daemon, arm);
        daemon.forget_failure(arm);
        daemon.notify_apps(method::ARM_STOPPED, ArmParams { arm: arm.clone() });
    }
    has_failed
}

async fn stop_arm(daemon: &Daemon, arm: &ArmId, kind: StopKind) -> Result<(), RpcError> {
    let (done, stopped) = oneshot::channel();
    daemon.arms().send(arm, Command::Stop(kind, done))?;
    let _ = stopped.await;
    Ok(())
}

pub async fn stop_session(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<SessionStopResult, RpcError> {
    let params = SessionStopParams {
        session: field(params.as_ref(), "session")?,
    };
    daemon.session_folders(&params.session)?;
    let arms = stop_arms_of(&daemon, &params.session).await;
    Ok(SessionStopResult { arms })
}

pub async fn stop_arms_of(daemon: &Daemon, session: &SessionId) -> Vec<ArmId> {
    let arms = daemon.arms().of_session(session);
    stop_all_of(daemon, &arms, StopKind::Arm).await;
    arms
}

pub async fn stop_every_arm(daemon: &Daemon) {
    let arms = daemon.arms().all();
    let _ = timeout(
        STOP_EVERY_ARM_LIMIT,
        stop_all_of(daemon, &arms, StopKind::Quit),
    )
    .await;
}

async fn stop_all_of(daemon: &Daemon, arms: &[ArmId], kind: StopKind) {
    let stops = arms.iter().map(|arm| stop_arm(daemon, arm, kind));
    futures::future::join_all(stops).await;
}

pub fn answer_permission(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = PermissionAnswerParams {
        permission: field(params, "permission")?,
        option: field(params, "option")?,
    };
    let closed = daemon
        .arms()
        .answer_permission(&params.permission, &params.option)?;
    daemon.notify_permission_closed(closed);
    Ok(Empty {})
}

pub fn list_permissions(
    daemon: &Daemon,
    params: Option<&Value>,
) -> Result<PermissionListResult, RpcError> {
    let params = PermissionListParams {
        session: field(params, "session")?,
    };
    if let Some(session) = &params.session {
        daemon.session_folders(session)?;
    }
    Ok(PermissionListResult {
        permissions: daemon.arms().list_permissions(params.session.as_ref()),
    })
}
