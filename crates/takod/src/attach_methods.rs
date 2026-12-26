use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tako_platform::running::look_up;
use tako_protocol::RpcError;
use tako_protocol::agent::AgentState;
use tako_protocol::arm::{AgentNotReadyData, ArmId, ArmParams};
use tako_protocol::attach::{ArmAttachResult, ArmCliStartedParams, NoAttachData};
use tako_protocol::code;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::types::{Empty, NotFoundData, SessionId};
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

use crate::agent_methods;
use crate::agents::env::AgentEnv;
use crate::arm_terminal;
use crate::arms::Command;
use crate::arms::agent_session::AgentSessionId;
use crate::arms::attach::{Owner, arm_works};
use crate::arms::cli_writes::CliWrites;
use crate::arms::holder::{Holder, ProcessMark};
use crate::arms::place::Place;
use crate::arms::writes::SavedBefore;
use crate::clients::ConnectionId;
use crate::comeback_methods::{no_worktree, place_of};
use crate::daemon::Daemon;
use crate::params::field;
use crate::pull_requests::go_on;
use crate::scratch::{self, ceiling};
use crate::session_methods::identify_folders;
use crate::sessions::AttachedArm;
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::trust_methods;

pub const SESSION_PLACEHOLDER: &str = "{session}";
pub const QUOTED_WORKTREE_PLACEHOLDER: &str = "{quoted_worktree}";
pub const PATH: &str = "PATH";
const CHECK_GAP: Duration = Duration::from_secs(1);
const LONGEST_LAST_SAVE: Duration = Duration::from_secs(20);

struct AttachCommand {
    program: PathBuf,
    args: Vec<String>,
    trusted_args: Vec<String>,
    note: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct Caller {
    pub connection: ConnectionId,
    pub process: Option<u32>,
}

pub struct ReadyArm {
    pub session: SessionId,
    pub record: ArmRecord,
    env: AgentEnv,
    command: AttachCommand,
}

pub struct ArmLock<'a> {
    daemon: &'a Daemon,
    arm: ArmId,
    owner: Owner,
    writes: Option<(Arc<CliWrites>, SavedBefore)>,
    is_kept: bool,
}

impl ArmLock<'_> {
    pub fn take<'a>(
        daemon: &'a Daemon,
        arm: &ArmId,
        owner: Owner,
        holder: Holder,
    ) -> Result<ArmLock<'a>, RpcError> {
        arm_record(daemon, arm)?.0.refuse_during_a_save()?;
        daemon.arms().lock(arm, owner.clone(), holder)?;
        Ok(ArmLock {
            daemon,
            arm: arm.clone(),
            owner,
            writes: None,
            is_kept: false,
        })
    }

    pub async fn write_as_one_turn(
        &mut self,
        daemon: &Arc<Daemon>,
        session: &SessionId,
        place: &Place,
    ) -> Result<(), RpcError> {
        let Some(folder) = place.your_folder() else {
            return Ok(());
        };
        let started = CliWrites::start(daemon, session, &self.arm, folder).await?;
        let writes = self.daemon.arms().cli_writes(&self.arm, started.writes);
        self.writes = started.saved.map(|saved| (writes, saved));
        Ok(())
    }

    pub fn keep(mut self) {
        if let Some((writes, saved)) = &self.writes {
            writes.remember(self.daemon, saved);
        }
        self.daemon.save_attached(&self.arm);
        self.is_kept = true;
    }
}

impl Drop for ArmLock<'_> {
    fn drop(&mut self) {
        if self.is_kept {
            return;
        }
        self.writes = None;
        if self.daemon.arms().give_back(&self.arm, &self.owner) {
            self.daemon.save_attached(&self.arm);
        }
    }
}

pub fn start(daemon: &Arc<Daemon>) {
    for attached in daemon.attached_arms() {
        let writes = CliWrites::again(daemon, &attached);
        let AttachedArm { arm, holder, .. } = attached;
        match holder.lost_cli(look_up) {
            Some(cli) => arm_terminal::end_lost_cli(daemon, arm, cli, writes),
            None => {
                let arms = daemon.arms();
                let _ = arms.lock_with(&arm, Owner::Nobody, holder, writes);
            }
        }
    }
    unlock_ended(daemon);
    tokio::spawn(unlock_when_the_cli_ends(Arc::clone(daemon)));
    tokio::spawn(save_when_a_cli_ended(Arc::clone(daemon)));
}

async fn save_when_a_cli_ended(daemon: Arc<Daemon>) {
    loop {
        let (arm, writes) = daemon.arms().next_last_save().await;
        writes.end(&daemon).await;
        daemon.arms().is_saved(&arm, writes);
        daemon.save_attached(&arm);
    }
}

pub async fn until_all_are_saved(daemon: &Daemon) {
    let saved = daemon.arms().until_all_are_saved();
    if timeout(LONGEST_LAST_SAVE, saved).await.is_err() {
        tracing::warn!("the save after a CLI goes on when takod starts again");
    }
}

async fn unlock_when_the_cli_ends(daemon: Arc<Daemon>) {
    loop {
        daemon.arms().until_one_is_attached().await;
        sleep(CHECK_GAP).await;
        unlock_ended(&daemon);
    }
}

pub fn unlock_ended(daemon: &Daemon) {
    for arm in daemon.arms().unlock_ended(look_up) {
        daemon.save_attached(&arm);
    }
}

pub async fn attach(
    daemon: Arc<Daemon>,
    caller: Caller,
    params: Option<Value>,
) -> Result<ArmAttachResult, RpcError> {
    let arm: ArmId = field(params.as_ref(), "arm")?;
    let ready = ready(&daemon, &arm).await?;
    let owner = Owner::Connection(caller.connection);
    let holder = Holder::tako(caller.mark(&arm)?);
    let mut lock = ArmLock::take(&daemon, &arm, owner, holder)?;
    let place = place_of(&ready.record)?;
    lock.write_as_one_turn(&daemon, &ready.session, place)
        .await?;
    let command = close_agent_session(&daemon, ready).await?;
    daemon.forget_failure(&arm);
    lock.keep();
    Ok(command)
}

pub async fn ready(daemon: &Arc<Daemon>, arm: &ArmId) -> Result<ReadyArm, RpcError> {
    daemon.arms().until_saved(arm).await;
    go_on::after_a_merge(daemon, arm).await?;
    let (file, record) = arm_record(daemon, arm)?;
    scratch::require(&daemon.config().home, &file)?;
    let mut env = daemon.agents().env().await;
    let mut command = attach_command(daemon, &record.agent, &env);
    if is_missing(&command) {
        env = agent_methods::read_your_path_in_a_call(daemon).await;
        command = attach_command(daemon, &record.agent, &env);
    }
    let command = command?;
    refuse_untrusted_config(daemon, &file, &record).await?;
    refuse_at_work(daemon, arm)?;
    saved_agent_session(daemon, arm)?;
    Ok(ReadyArm {
        session: file.session,
        record,
        env,
        command,
    })
}

pub async fn close_agent_session(
    daemon: &Arc<Daemon>,
    ready: ReadyArm,
) -> Result<ArmAttachResult, RpcError> {
    let arm = &ready.record.arm;
    refuse_waiting_prompts(daemon, arm)?;
    stop_runner(daemon, arm).await?;
    let (file, record) = arm_record(daemon, arm)?;
    refuse_untrusted_config(daemon, &file, &record).await?;
    refuse_waiting_prompts(daemon, arm)?;
    let session = FilledIn {
        agent_session: saved_agent_session(daemon, arm)?,
        folder: place_of(&ready.record)?.folder(),
    };
    let mut attach = filled(ready.command, &session, &ready.env);
    if let Some((name, value)) = ceiling::for_programs_in(&daemon.config().home, &file) {
        attach
            .env
            .insert(name, value.to_string_lossy().into_owned());
    }
    Ok(attach)
}

pub async fn detach(
    daemon: Arc<Daemon>,
    connection: ConnectionId,
    params: Option<Value>,
) -> Result<Empty, RpcError> {
    let params = ArmParams {
        arm: field(params.as_ref(), "arm")?,
    };
    daemon.arms().unlock(&params.arm, connection, look_up)?;
    daemon.arms().until_saved(&params.arm).await;
    daemon.save_attached(&params.arm);
    Ok(Empty {})
}

pub fn cli_started(
    daemon: &Daemon,
    connection: ConnectionId,
    params: Option<&Value>,
) -> Result<Empty, RpcError> {
    let params = ArmCliStartedParams {
        arm: field(params, "arm")?,
        process: field(params, "process")?,
    };
    let holder = daemon.arms().holder_for(&params.arm, connection)?;
    let tako = holder.tako.map(|tako| tako.process);
    match look_up(params.process) {
        Ok(None) => Ok(Empty {}),
        Ok(Some(running)) if Some(running.parent) == tako => {
            let cli = ProcessMark::new(params.process, running);
            daemon.arms().cli_started(&params.arm, connection, cli)?;
            daemon.save_attached(&params.arm);
            Ok(Empty {})
        }
        Ok(Some(_)) | Err(_) => Err(RpcError::invalid_request(format!(
            "Process {} isn't {}'s CLI.",
            params.process, params.arm
        ))),
    }
}

impl Caller {
    fn mark(self, arm: &ArmId) -> Result<ProcessMark, RpcError> {
        self.process
            .and_then(|process| ProcessMark::of(process, look_up))
            .ok_or_else(|| {
                RpcError::internal(format!("Can't tell which process wants to open {arm}."))
            })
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
        .ok_or_else(|| not_on_path(agent, &name, env))?;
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

async fn refuse_untrusted_config(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    record: &ArmRecord,
) -> Result<(), RpcError> {
    if let Some(your_folder) = record.your_folder() {
        trust_methods::arm::look_again(daemon, your_folder).await?;
    }
    refuse_an_untrusted_repo(daemon, file, record).await?;
    trust_methods::arm::refuse_a_changed_worktree(daemon, &record.arm).await
}

async fn refuse_an_untrusted_repo(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    record: &ArmRecord,
) -> Result<(), RpcError> {
    let folders = checked_folders_of(daemon, file, record).await;
    let untrusted = if folders.is_empty() {
        file.folder_of(&record.repo).map(Path::to_path_buf)
    } else {
        match daemon.trust().not_trusted(&folders).into_iter().next() {
            Some(folder) => Some(folder),
            None => return Ok(()),
        }
    };
    match untrusted.as_deref().or(record.worktree_folder()) {
        Some(folder) => {
            let own = RepoOrFolder::of(Some(&record.repo));
            Err(RpcError::not_trusted(folder, own))
        }
        None => Err(no_worktree(&record.arm)),
    }
}

async fn checked_folders_of(
    daemon: &Arc<Daemon>,
    file: &SessionFile,
    record: &ArmRecord,
) -> Vec<PathBuf> {
    let identified = identify_folders(daemon, file.folders.clone()).await;
    trust_methods::check_unchecked(daemon, &identified.repos).await;
    identified
        .repos
        .into_iter()
        .filter(|(folder, repo)| {
            repo.as_ref() == Some(&record.repo) || record.your_folder() == Some(folder)
        })
        .map(|(folder, _)| folder)
        .collect()
}

fn is_missing(command: &Result<AttachCommand, RpcError>) -> bool {
    command
        .as_ref()
        .is_err_and(|error| error.code == code::AGENT_NOT_READY)
}

fn not_on_path(agent: &str, program: &str, env: &AgentEnv) -> RpcError {
    RpcError::agent_not_ready(AgentNotReadyData {
        agent: agent.to_string(),
        state: AgentState::NotInstalled,
        reason: env
            .why_it_cant_find(program)
            .unwrap_or_else(|| format!("{program} isn't on your PATH.")),
    })
}

fn refuse_at_work(daemon: &Daemon, arm: &ArmId) -> Result<(), RpcError> {
    refuse_waiting_prompts(daemon, arm)?;
    if daemon.arms().working().contains(arm) {
        return Err(arm_works(arm));
    }
    Ok(())
}

fn refuse_waiting_prompts(daemon: &Daemon, arm: &ArmId) -> Result<(), RpcError> {
    let (_, record) = arm_record(daemon, arm)?;
    if record.queue.is_empty() {
        Ok(())
    } else {
        Err(arm_works(arm))
    }
}

pub async fn stop_runner(daemon: &Daemon, arm: &ArmId) -> Result<(), RpcError> {
    let (done, closed) = oneshot::channel();
    if daemon.arms().send(arm, Command::Attach(done)).is_err() {
        return Ok(());
    }
    match closed.await {
        Ok(false) => Err(arm_works(arm)),
        Ok(true) | Err(_) => Ok(()),
    }
}

fn saved_agent_session(daemon: &Daemon, arm: &ArmId) -> Result<AgentSessionId, RpcError> {
    let (_, record) = arm_record(daemon, arm)?;
    record
        .usable_agent_session()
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
    folder: &'a Path,
}

fn filled(command: AttachCommand, session: &FilledIn, env: &AgentEnv) -> ArmAttachResult {
    let quoted_worktree = quoted_real_path(session.folder);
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
        folder: session.folder.to_path_buf(),
        env: BTreeMap::from([(PATH.to_string(), env.path.to_string_lossy().into_owned())]),
        note: command.note,
    }
}

fn quoted_real_path(path: &Path) -> String {
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Value::String(real.to_string_lossy().into_owned()).to_string()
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
            ..AgentEnv::default()
        }
    }

    fn session(folder: &Path) -> FilledIn<'_> {
        FilledIn {
            agent_session: AgentSessionId::parse("abc").unwrap(),
            folder,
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
