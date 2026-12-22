use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::agent::AgentState;
use tako_protocol::arm::{AgentNotReadyData, ArmId, ArmParams};
use tako_protocol::attach::{ArmAttachResult, NoAttachData};
use tako_protocol::code;
use tako_protocol::storage::RepoId;
use tako_protocol::types::{Empty, NotFoundData};
use tako_protocol::{RpcError, method};
use tokio::sync::oneshot;

use crate::agents::env::AgentEnv;
use crate::arms::Command;
use crate::arms::agent_session::AgentSessionId;
use crate::arms::attach::arm_busy;
use crate::clients::ConnectionId;
use crate::daemon::Daemon;
use crate::params::field;
use crate::session_methods::{self, identify_folders};
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::trust_methods;

pub const SESSION_PLACEHOLDER: &str = "{session}";
pub const QUOTED_WORKTREE_PLACEHOLDER: &str = "{quoted_worktree}";
pub const PATH: &str = "PATH";

struct AttachCommand {
    program: PathBuf,
    args: Vec<String>,
    trusted_args: Vec<String>,
    note: Option<String>,
}

pub async fn attach(
    daemon: Arc<Daemon>,
    connection: ConnectionId,
    params: Option<Value>,
) -> Result<ArmAttachResult, RpcError> {
    let arm: ArmId = field(params.as_ref(), "arm")?;
    let (file, record) = arm_record(&daemon, &arm)?;
    let env = daemon.agents().env().await;
    let command = attach_command(&daemon, &record.agent, &env)?;
    refuse_an_untrusted_repo(&daemon, &file, &record).await?;
    arm_record(&daemon, &arm)?;
    daemon.arms().lock_for_attach(&arm, connection)?;
    match close_agent_session(&daemon, &record).await {
        Ok(agent_session) => {
            daemon.forget_failure(&arm);
            notify_session_changed(&daemon, &arm);
            let session = FilledIn {
                agent_session,
                worktree: &record.worktree,
            };
            Ok(filled(command, &session, &env))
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

pub fn arm_record(daemon: &Daemon, arm: &ArmId) -> Result<(SessionFile, ArmRecord), RpcError> {
    let not_found = || RpcError::not_found("arm", &arm.0);
    let session = daemon.session_of(arm).ok_or_else(not_found)?;
    let file = daemon.session_file(&session)?;
    let record = file.arm(arm).cloned().ok_or_else(not_found)?;
    Ok((file, record))
}

fn attach_command(daemon: &Daemon, agent: &str, env: &AgentEnv) -> Result<AttachCommand, RpcError> {
    let no_attach = || {
        let data = NoAttachData {
            agent: agent.to_string(),
        };
        RpcError::no_attach(data, &daemon.agents().shown_name(agent))
    };
    let attach = daemon.agents().attach(agent).ok_or_else(no_attach)?;
    let mut words = words_of(&attach.command).into_iter();
    let name = words.next().ok_or_else(no_attach)?;
    let program = env
        .find(Path::new(&name))
        .ok_or_else(|| not_on_path(agent, &name))?;
    Ok(AttachCommand {
        program,
        args: words.collect(),
        trusted_args: attach.trusted.as_deref().map(words_of).unwrap_or_default(),
        note: attach.note,
    })
}

fn words_of(template: &str) -> Vec<String> {
    template.split_whitespace().map(str::to_string).collect()
}

async fn refuse_an_untrusted_repo(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    record: &ArmRecord,
) -> Result<(), RpcError> {
    let folders = checked_folders_of(daemon, file, &record.repo).await;
    let untrusted = if folders.is_empty() {
        file.folder_of(&record.repo).map(Path::to_path_buf)
    } else {
        match daemon.trust().not_trusted(&folders).into_iter().next() {
            Some(folder) => Some(folder),
            None => return Ok(()),
        }
    };
    Err(RpcError::not_trusted(
        untrusted.as_deref().unwrap_or(&record.worktree),
    ))
}

async fn checked_folders_of(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    repo: &RepoId,
) -> Vec<PathBuf> {
    let identified = identify_folders(daemon, file.folders.clone()).await;
    trust_methods::check_unchecked(daemon, &identified).await;
    identified
        .into_iter()
        .filter(|(_, folder_repo)| folder_repo.as_ref() == Some(repo))
        .map(|(folder, _)| folder)
        .collect()
}

fn not_on_path(agent: &str, program: &str) -> RpcError {
    RpcError::agent_not_ready(AgentNotReadyData {
        agent: agent.to_string(),
        state: AgentState::NotInstalled,
        reason: format!("{program} isn't on your PATH."),
    })
}

async fn close_agent_session(
    daemon: &Daemon,
    record: &ArmRecord,
) -> Result<AgentSessionId, RpcError> {
    refuse_waiting_prompts(daemon, &record.arm)?;
    stop_runner(daemon, &record.arm).await?;
    refuse_waiting_prompts(daemon, &record.arm)?;
    saved_agent_session(daemon, &record.arm)
}

fn refuse_waiting_prompts(daemon: &Daemon, arm: &ArmId) -> Result<(), RpcError> {
    let (_, record) = arm_record(daemon, arm)?;
    if record.queue.is_empty() {
        Ok(())
    } else {
        Err(arm_busy(arm, false))
    }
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

fn saved_agent_session(daemon: &Daemon, arm: &ArmId) -> Result<AgentSessionId, RpcError> {
    let (_, record) = arm_record(daemon, arm)?;
    record
        .agent_session
        .and_then(|saved| AgentSessionId::parse(&saved))
        .ok_or_else(|| no_agent_session(arm))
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

struct FilledIn<'a> {
    agent_session: AgentSessionId,
    worktree: &'a Path,
}

fn filled(command: AttachCommand, session: &FilledIn, env: &AgentEnv) -> ArmAttachResult {
    let quoted_worktree = quoted_real_path(session.worktree);
    let args = command
        .args
        .iter()
        .chain(&command.trusted_args)
        .map(|arg| {
            arg.replace(SESSION_PLACEHOLDER, session.agent_session.as_str())
                .replace(QUOTED_WORKTREE_PLACEHOLDER, &quoted_worktree)
        })
        .collect();
    ArmAttachResult {
        command: command.program,
        args,
        folder: session.worktree.to_path_buf(),
        env: BTreeMap::from([(PATH.to_string(), env.path.to_string_lossy().into_owned())]),
        note: command.note,
    }
}

fn quoted_real_path(path: &Path) -> String {
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Value::String(real.to_string_lossy().into_owned()).to_string()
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

    const CODEX_TRUST: &str = "-c projects={{quoted_worktree}={trust_level=\"trusted\"}}";

    fn command() -> AttachCommand {
        AttachCommand {
            program: PathBuf::from("/bin/codex"),
            args: vec!["resume".to_string(), SESSION_PLACEHOLDER.to_string()],
            trusted_args: words_of(CODEX_TRUST),
            note: Some("Pick Yes.".to_string()),
        }
    }

    fn env() -> AgentEnv {
        AgentEnv {
            path: "/bin".into(),
        }
    }

    fn session(worktree: &Path) -> FilledIn<'_> {
        FilledIn {
            agent_session: AgentSessionId::parse("abc").unwrap(),
            worktree,
        }
    }

    fn trusted_projects(arg: &str) -> toml::Table {
        let value = arg.strip_prefix("projects=").unwrap();
        let parsed: toml::Table = toml::from_str(&format!("_x_ = {value}")).unwrap();
        parsed["_x_"].as_table().unwrap().clone()
    }

    #[test]
    fn the_agent_session_id_fills_the_placeholder() {
        let result = filled(command(), &session(Path::new("/work")), &env());
        assert_eq!(result.args[..2], ["resume", "abc"]);
        assert_eq!(result.folder, Path::new("/work"));
        assert_eq!(result.env[PATH], "/bin");
        assert_eq!(result.note.as_deref(), Some("Pick Yes."));
    }

    #[test]
    fn the_trusted_args_follow_with_the_worktree_as_one_key() {
        let worktree = Path::new("/Users/me/github.com/api.v2");
        let result = filled(command(), &session(worktree), &env());
        assert_eq!(result.args[..3], ["resume", "abc", "-c"]);
        let projects = trusted_projects(&result.args[3]);
        assert_eq!(
            projects["/Users/me/github.com/api.v2"]["trust_level"].as_str(),
            Some("trusted")
        );
    }

    #[test]
    fn the_quoted_worktree_escapes_quotes_and_backslashes() {
        let worktree = Path::new("/work/a \"b\" \\c");
        let result = filled(command(), &session(worktree), &env());
        let projects = trusted_projects(&result.args[3]);
        assert!(projects.contains_key("/work/a \"b\" \\c"));
    }
}
