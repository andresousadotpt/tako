use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use agent_client_protocol::v1::schema::McpServer;
use tako_platform::sandbox::{Command, Confined, SandboxState};

use super::fallback::{self, BotSandbox};
use super::paths::Slots;
use super::sandbox::{BotFolders, bot_policy, mcp_server_policy};
use super::{scripts, watch, wrap};
use crate::acp::process::AgentProcess;
use crate::agents::adapter::ADAPTERS_FOLDER;
use crate::agents::download::INSTALLED_AGENTS;
use crate::agents::node::NODE_FOLDER;
use crate::agents::profile::{BotNeeds, Sandbox};
use crate::agents::start::StartPlan;
use crate::arms::runner::ArmSpec;
use crate::arms::temp::create;
use crate::confined_processes;
use crate::daemon::Daemon;

const PROGRAM_FOLDERS: [&str; 3] = [ADAPTERS_FOLDER, INSTALLED_AGENTS, NODE_FOLDER];
const NO_HOME: &str = "tako can't find your home folder.";

pub async fn state(daemon: &Arc<Daemon>) -> SandboxState {
    let check = || async {
        let sandbox = Arc::clone(&daemon.config().sandbox);
        tokio::task::spawn_blocking(move || sandbox.check())
            .await
            .unwrap_or_else(|error| SandboxState::Missing(error.to_string()))
    };
    let checked = &daemon.bots().checked_sandbox;
    checked.get_or_init(check).await.clone()
}

pub async fn choose(daemon: &Arc<Daemon>, agent: &str) -> BotSandbox {
    let state = state(daemon).await;
    let shown_name = daemon.agents().shown_name(agent);
    fallback::before_start(&shown_name, sandbox_of(daemon, agent).as_ref(), &state)
}

pub fn after_early_exit(
    daemon: &Daemon,
    spec: &ArmSpec,
    process: &AgentProcess,
) -> Option<BotSandbox> {
    let stderr = process.last_stderr_lines(&daemon.secret_values());
    let stderr = stderr
        .lines()
        .find(|line| daemon.config().sandbox.failed_to_start(line))?;
    let sandbox = sandbox_of(daemon, &spec.agent);
    let backend = daemon.config().sandbox.as_ref();
    tracing::warn!(stderr, "tako's sandbox didn't start for a bot");
    fallback::after_early_exit(&spec.shown_name, sandbox.as_ref(), backend, stderr)
}

pub fn confine(
    daemon: &Daemon,
    spec: &ArmSpec,
    choice: &BotSandbox,
    plan: StartPlan,
    worktree: &Path,
) -> Result<StartPlan, String> {
    if let BotSandbox::AgentOnly(why) = choice {
        let why = Some(why.clone());
        daemon.change_bot_run(&spec.session, |run| run.only_the_agents_sandbox = why);
    }
    let folders = folders_of(daemon, spec, worktree)?;
    let sandbox = sandbox_of(daemon, &spec.agent);
    let needs = sandbox
        .as_ref()
        .map(|sandbox| sandbox.bot.clone())
        .unwrap_or_default();
    let tmp = folders.tmp();
    let slots = Slots {
        home: &folders.home,
        tmp: &tmp,
        worktree: &folders.worktree,
    };
    let watched = watch::watched_files(&needs.protect, &slots)?;
    daemon.bots().watch_from_now(&spec.session, watched);
    let scripts = scripts::read(&needs.protect, &slots)?;
    let policy = bot_policy(&needs, &folders, &scripts.paths)?;
    let backend = daemon.config().sandbox.as_ref();
    wrap::fit(choice, plan, sandbox.as_ref(), backend, &policy)
}

pub fn confine_a_command(
    daemon: &Daemon,
    folder: &Path,
    temp: &Path,
    command: Command,
) -> Result<Command, String> {
    let folders = folders_in(daemon, temp, folder)?;
    let policy = bot_policy(&BotNeeds::default(), &folders, &[])?;
    let wrapped = daemon.config().sandbox.wrap(command, &policy);
    wrapped.map_err(|error| error.to_string())
}

pub async fn end_what_left_the_group(folder: &Path) -> bool {
    let confined = match folder.parent() {
        Some(around) => Confined::to(folder, around),
        None => return true,
    };
    match confined {
        Ok(confined) => confined_processes::end_every(&confined).await,
        Err(error) => {
            tracing::warn!(%error, "can't look for programs that a bot left running");
            true
        }
    }
}

pub fn wrap_servers(
    daemon: &Daemon,
    spec: &ArmSpec,
    worktree: &Path,
    servers: Vec<McpServer>,
) -> Result<Vec<McpServer>, String> {
    let policy = mcp_server_policy(&folders_of(daemon, spec, worktree)?);
    let backend = daemon.config().sandbox.as_ref();
    servers
        .into_iter()
        .map(|server| match server {
            McpServer::Stdio(stdio) => wrap::mcp_server(backend, stdio, &policy)
                .map(McpServer::Stdio)
                .map_err(|error| error.to_string()),
            other => Ok(other),
        })
        .collect()
}

fn sandbox_of(daemon: &Daemon, agent: &str) -> Option<Sandbox> {
    daemon.agents().profile(agent)?.sandbox
}

fn folders_of(daemon: &Daemon, spec: &ArmSpec, worktree: &Path) -> Result<BotFolders, String> {
    folders_in(daemon, &spec.temp, worktree)
}

fn folders_in(daemon: &Daemon, temp: &Path, worktree: &Path) -> Result<BotFolders, String> {
    let config = daemon.config();
    let home = config.user_home().ok_or(NO_HOME)?;
    create(&temp.join(crate::sandbox_rules::TMP_FOLDER)).map_err(said(temp))?;
    let tako_home = real(&config.home)?;
    Ok(BotFolders {
        home: real(&home)?,
        worktree: real(worktree)?,
        programs: PROGRAM_FOLDERS
            .iter()
            .map(|folder| tako_home.join(folder))
            .collect(),
        arm_temp: real(temp)?,
        tako_home,
    })
}

fn real(path: &Path) -> Result<PathBuf, String> {
    fs::canonicalize(path).map_err(said(path))
}

fn said(path: &Path) -> impl FnOnce(io::Error) -> String {
    move |error| format!("Can't open {}: {error}", path.display())
}
