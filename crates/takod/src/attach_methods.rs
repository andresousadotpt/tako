use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::agent::AgentState;
use tako_protocol::arm::{AgentNotReadyData, ArmId, ArmParams};
use tako_protocol::attach::{ArmAttachResult, NoAttachData};
use tako_protocol::code;
use tako_protocol::types::{Empty, NotFoundData};
use tako_protocol::{RpcError, method};
use tokio::sync::oneshot;

use crate::agents::env::AgentEnv;
use crate::arm_methods;
use crate::arms::Command;
use crate::arms::attach::arm_busy;
use crate::clients::ConnectionId;
use crate::daemon::Daemon;
use crate::params::field;
use crate::session_methods::{self, identify_folders};
use crate::sessions::file::{ArmRecord, SessionFile};

pub const SESSION_PLACEHOLDER: &str = "{session}";
pub const PATH: &str = "PATH";

struct AttachCommand {
    program: PathBuf,
    args: Vec<String>,
}

pub async fn attach(
    daemon: Arc<Daemon>,
    connection: ConnectionId,
    params: Option<Value>,
) -> Result<ArmAttachResult, RpcError> {
    let arm: ArmId = field(params.as_ref(), "arm")?;
    let (_, record) = arm_record(&daemon, &arm)?;
    let env = daemon.agents().env().await;
    let command = attach_command(&daemon, &record.agent, &env)?;
    daemon.arms().lock_for_attach(&arm, connection)?;
    match close_agent_session(&daemon, &record).await {
        Ok(agent_session) => {
            notify_session_changed(&daemon, &arm);
            Ok(filled(command, &agent_session, &record.worktree, &env))
        }
        Err(error) => {
            let _ = daemon.arms().unlock(&arm, connection);
            Err(error)
        }
    }
}

pub fn detach(
    daemon: &Daemon,
    connection: ConnectionId,
    params: Option<&Value>,
) -> Result<Empty, RpcError> {
    let params = ArmParams {
        arm: field(params, "arm")?,
    };
    daemon.arms().unlock(&params.arm, connection)?;
    notify_session_changed(daemon, &params.arm);
    Ok(Empty {})
}

pub fn release(daemon: &Daemon, connection: ConnectionId) {
    for arm in daemon.arms().unlock_every_arm_of(connection) {
        notify_session_changed(daemon, &arm);
    }
}

pub async fn bring_back(daemon: &Arc<Daemon>, arm: &ArmId) {
    if daemon.arms().is_running(arm) || daemon.arms().is_attached(arm) {
        return;
    }
    let Ok((file, record)) = arm_record(daemon, arm) else {
        return;
    };
    if record.agent_session.is_none() {
        return;
    }
    let identified = identify_folders(daemon, file.folders.clone()).await;
    arm_methods::restore_arm(daemon, &file, &record, &identified).await;
}

fn arm_record(daemon: &Daemon, arm: &ArmId) -> Result<(SessionFile, ArmRecord), RpcError> {
    let not_found = || RpcError::not_found("arm", &arm.0);
    let session = daemon.session_of(arm).ok_or_else(not_found)?;
    let file = daemon.session_file(&session)?;
    let record = file.arm(arm).cloned().ok_or_else(not_found)?;
    Ok((file, record))
}

fn attach_command(daemon: &Daemon, agent: &str, env: &AgentEnv) -> Result<AttachCommand, RpcError> {
    let no_attach = || {
        RpcError::no_attach(NoAttachData {
            agent: agent.to_string(),
        })
    };
    let template = daemon.agents().attach(agent).ok_or_else(no_attach)?;
    let mut words = template.split_whitespace().map(str::to_string);
    let name = words.next().ok_or_else(no_attach)?;
    let program = env
        .find(Path::new(&name))
        .ok_or_else(|| not_on_path(agent, &name))?;
    Ok(AttachCommand {
        program,
        args: words.collect(),
    })
}

fn not_on_path(agent: &str, program: &str) -> RpcError {
    RpcError::agent_not_ready(AgentNotReadyData {
        agent: agent.to_string(),
        state: AgentState::NotInstalled,
        reason: format!("{program} isn't on your PATH."),
    })
}

async fn close_agent_session(daemon: &Daemon, record: &ArmRecord) -> Result<String, RpcError> {
    let queued = daemon.arms().queued_prompts(&record.agent, &record.arm);
    if !queued.is_empty() {
        return Err(arm_busy(&record.arm, false));
    }
    stop_runner(daemon, &record.arm).await?;
    saved_agent_session(daemon, &record.arm)
}

async fn stop_runner(daemon: &Daemon, arm: &ArmId) -> Result<(), RpcError> {
    let (done, closed) = oneshot::channel();
    if daemon.arms().send(arm, Command::Attach(done)).is_err() {
        return Ok(());
    }
    match closed.await {
        Ok(false) => Err(arm_busy(arm, false)),
        Ok(true) | Err(_) => Ok(()),
    }
}

fn saved_agent_session(daemon: &Daemon, arm: &ArmId) -> Result<String, RpcError> {
    let (_, record) = arm_record(daemon, arm)?;
    record.agent_session.ok_or_else(|| no_agent_session(arm))
}

fn no_agent_session(arm: &ArmId) -> RpcError {
    RpcError::new(
        code::NOT_FOUND,
        format!("{arm} has no agent session yet. Prompt it in tako first."),
    )
    .with_data(NotFoundData {
        kind: "agent_session".to_string(),
        id: arm.0.clone(),
    })
}

fn filled(
    command: AttachCommand,
    agent_session: &str,
    worktree: &Path,
    env: &AgentEnv,
) -> ArmAttachResult {
    let args = command
        .args
        .iter()
        .map(|arg| arg.replace(SESSION_PLACEHOLDER, agent_session))
        .collect();
    ArmAttachResult {
        command: command.program,
        args,
        folder: worktree.to_path_buf(),
        env: BTreeMap::from([(PATH.to_string(), env.path.to_string_lossy().into_owned())]),
    }
}

fn notify_session_changed(daemon: &Daemon, arm: &ArmId) {
    let Some(session) = daemon.session_of(arm) else {
        return;
    };
    if let Ok(file) = daemon.session_file(&session) {
        daemon.notify_apps(
            method::SESSION_CHANGED,
            session_methods::info(daemon, &file),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_session_id_fills_the_placeholder() {
        let command = AttachCommand {
            program: PathBuf::from("/bin/claude"),
            args: vec!["--resume".to_string(), SESSION_PLACEHOLDER.to_string()],
        };
        let env = AgentEnv {
            path: "/bin".into(),
        };
        let result = filled(command, "abc", Path::new("/work"), &env);
        assert_eq!(result.args, ["--resume", "abc"]);
        assert_eq!(result.folder, Path::new("/work"));
        assert_eq!(result.env[PATH], "/bin");
    }
}
