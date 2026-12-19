use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tako_protocol::arm::{
    AgentNotReadyData, ArmHistoryResult, ArmId, ArmParams, ArmPromptParams, ArmStartParams,
    ArmStartResult, SessionStopParams, SessionStopResult,
};
use tako_protocol::permission::{
    PermissionAnswerParams, PermissionListParams, PermissionListResult,
};
use tako_protocol::types::Empty;
use tako_protocol::{RpcError, method};
use tokio::sync::oneshot;
use tokio::time::timeout;

use crate::agents::start::StartPlan;
use crate::arms::Command;
use crate::arms::runner::{self, ArmSpec, DEFAULT_MODE};
use crate::daemon::Daemon;
use crate::params::field;

pub const STOP_EVERY_ARM_LIMIT: Duration = Duration::from_secs(10);

pub async fn start(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ArmStartResult, RpcError> {
    let params = ArmStartParams {
        session: field(params.as_ref(), "session")?,
        agent: field(params.as_ref(), "agent")?,
        prompt: field(params.as_ref(), "prompt")?,
    };
    daemon.refuse_new_work()?;
    let folders = daemon.session_folders(&params.session)?;
    let folder = folders
        .first()
        .cloned()
        .ok_or_else(|| RpcError::invalid_params("session"))?;
    let plan = plan(&daemon, &params.agent).await?;
    let (arm, commands) = daemon.arms().add(&params.session, &params.agent);
    let spec = ArmSpec {
        arm: arm.clone(),
        session: params.session,
        modes: daemon.agents().modes(&params.agent),
        agent: params.agent,
        folder,
        mode: DEFAULT_MODE,
        plan,
    };
    tokio::spawn(runner::run(Arc::clone(&daemon), spec, commands));
    daemon.arms().submit(&arm, params.prompt)?;
    Ok(ArmStartResult { arm })
}

async fn plan(daemon: &Arc<Daemon>, agent: &str) -> Result<StartPlan, RpcError> {
    let env = daemon.agents().env().await;
    let planner = Arc::clone(daemon);
    let name = agent.to_string();
    let planned = tokio::task::spawn_blocking(move || planner.agents().start_plan(&name, &env))
        .await
        .map_err(|error| RpcError::internal(error.to_string()))?;
    planned.map_err(|not_ready| {
        RpcError::agent_not_ready(AgentNotReadyData {
            agent: agent.to_string(),
            state: not_ready.state,
            reason: not_ready.reason,
        })
    })
}

pub fn prompt(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = ArmPromptParams {
        arm: field(params, "arm")?,
        prompt: field(params, "prompt")?,
    };
    daemon.arms().submit(&params.arm, params.prompt)?;
    Ok(Empty {})
}

pub fn cancel(daemon: &Daemon, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = ArmParams {
        arm: field(params, "arm")?,
    };
    daemon.arms().send(&params.arm, Command::Cancel)?;
    Ok(Empty {})
}

pub fn history(daemon: &Daemon, params: Option<&Value>) -> Result<ArmHistoryResult, RpcError> {
    let params = ArmParams {
        arm: field(params, "arm")?,
    };
    let updates = daemon.arms().history(&params.arm)?;
    Ok(ArmHistoryResult { updates })
}

pub async fn stop(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = ArmParams {
        arm: field(params.as_ref(), "arm")?,
    };
    stop_arm(&daemon, &params.arm).await?;
    Ok(Empty {})
}

async fn stop_arm(daemon: &Daemon, arm: &ArmId) -> Result<(), RpcError> {
    let (done, stopped) = oneshot::channel();
    daemon.arms().send(arm, Command::Stop(done))?;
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
    let arms = daemon.arms().of_session(&params.session);
    stop_all_of(&daemon, &arms).await;
    Ok(SessionStopResult { arms })
}

pub async fn stop_every_arm(daemon: &Daemon) {
    let arms = daemon.arms().all();
    let _ = timeout(STOP_EVERY_ARM_LIMIT, stop_all_of(daemon, &arms)).await;
}

async fn stop_all_of(daemon: &Daemon, arms: &[ArmId]) {
    let stops = arms.iter().map(|arm| stop_arm(daemon, arm));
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
    daemon.notify_apps(method::PERMISSION_CLOSED, closed);
    Ok(Empty {})
}

pub fn list_permissions(
    daemon: &Daemon,
    params: Option<&Value>,
) -> Result<PermissionListResult, RpcError> {
    let params = PermissionListParams {
        session: field(params, "session")?,
    };
    daemon.session_folders(&params.session)?;
    Ok(PermissionListResult {
        permissions: daemon.arms().list_permissions(&params.session),
    })
}
