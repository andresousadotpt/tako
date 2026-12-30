use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::sync::Arc;

use serde_json::Map;
use tako_platform::account::locale;
use tako_platform::pty::{ProcessSession, PtyCommand, StartAs};
use tako_platform::running::look_up;
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::attach::ArmAttachResult;
use tako_protocol::terminal::{GridSize, Terminal};
use tako_protocol::types::{RunningCli, SessionId, TerminalId};

use crate::agents::start::StartPlan;
use crate::arm_methods::with_own_sandbox;
use crate::arms::arm_not_found;
use crate::arms::attach::Owner;
use crate::arms::cli_writes::CliWrites;
use crate::arms::holder::{Holder, ProcessMark};
use crate::attach_methods::{self, ArmLock};
use crate::comeback_methods::place_of;
use crate::daemon::Daemon;
use crate::git::is_about_a_repo;
use crate::terminal_methods::{listener, reserve, start_program};
use crate::terminals::shell::about_the_terminal;
use crate::terminals::{Leftovers, Origin, Start, end_every_process_of};

const LANGUAGE: &str = "LANG";

pub async fn open(
    daemon: &Arc<Daemon>,
    session: SessionId,
    size: GridSize,
    arm: &ArmId,
) -> Result<Terminal, RpcError> {
    if daemon.session_of(arm).as_ref() != Some(&session) {
        return Err(arm_not_found(arm));
    }
    let ready = attach_methods::ready(daemon, arm).await?;
    let agent = ready.record.agent.clone();
    let repo = ready.record.repo.clone();
    let place = reserve(daemon)?;
    let terminal = place.terminal();
    let owner = Owner::Terminal(terminal.clone());
    let mut lock = ArmLock::take(daemon, arm, owner, Holder::default())?;
    let place_of_arm = place_of(&ready.record)?;
    lock.write_as_one_turn(daemon, &session, place_of_arm)
        .await?;
    let command = attach_methods::close_agent_session(daemon, ready).await?;
    let origin = Origin {
        session: session.clone(),
        folder: command.folder.clone(),
        cli: Some(RunningCli {
            arm: arm.clone(),
            agent_name: daemon.agents().shown_name(&agent),
            repo,
        }),
    };
    let opened = start_program(daemon, size, cli(daemon, &agent, command)).await?;
    keep_process(daemon, arm, &terminal, opened.handle.pty.process());
    daemon.forget_failure(arm);
    lock.keep();
    let listener = listener(daemon, terminal, session, Some(arm.clone()));
    Ok(place.take(origin, opened, listener))
}

fn keep_process(daemon: &Daemon, arm: &ArmId, terminal: &TerminalId, process: u32) {
    if let Some(mark) = ProcessMark::of(process, look_up) {
        daemon.arms().cli_runs_in(arm, terminal, mark);
    }
}

fn cli(daemon: &Daemon, agent: &str, attach: ArmAttachResult) -> Start {
    let own = StartPlan {
        program: attach.command.clone(),
        args: Vec::new(),
        env: attach
            .env
            .into_iter()
            .map(|(name, value)| (name, value.into()))
            .collect(),
        meta: Map::new(),
    };
    let own = with_own_sandbox(daemon, agent, own);
    Start {
        title: daemon.agents().shown_name(agent),
        command: PtyCommand {
            program: attach.command,
            start_as: StartAs::Program { args: attach.args },
            folder: attach.folder,
            env: environment_with(own.env),
        },
        leftovers: Leftovers::End,
    }
}

pub fn environment_with(own: Vec<(String, OsString)>) -> BTreeMap<String, OsString> {
    let inherited =
        env::vars_os().filter_map(|(name, value)| Some((name.into_string().ok()?, value)));
    environment(inherited, own, locale())
}

fn environment(
    inherited: impl Iterator<Item = (String, OsString)>,
    own: Vec<(String, OsString)>,
    locale: String,
) -> BTreeMap<String, OsString> {
    let mut variables: BTreeMap<String, OsString> = inherited
        .filter(|(name, _)| !is_about_a_repo(name))
        .chain(own)
        .chain(about_the_terminal())
        .collect();
    variables
        .entry(LANGUAGE.to_string())
        .or_insert(locale.into());
    variables
}

pub fn release(daemon: &Daemon, arm: &ArmId, owner: &Owner) {
    if daemon.arms().release(arm, owner, look_up) {
        daemon.save_attached(arm);
    }
}

pub fn end_lost_cli(daemon: &Arc<Daemon>, arm: ArmId, cli: ProcessMark, writes: Option<CliWrites>) {
    let holder = Holder::terminal_cli(cli);
    let locked = daemon
        .arms()
        .lock_with(&arm, Owner::Cleanup, holder, writes);
    if locked.is_err() {
        return;
    }
    let daemon = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || {
        if let Some(session) = lost_session(cli) {
            end_every_process_of(session);
        }
        release(&daemon, &arm, &Owner::Cleanup);
    });
}

fn lost_session(cli: ProcessMark) -> Option<ProcessSession> {
    let session = ProcessSession::led_by(cli.process)?;
    cli.surely_runs(look_up).then_some(session)
}

#[cfg(test)]
mod tests {
    use tako_protocol::VERSION;

    use super::*;

    #[test]
    fn the_cli_gets_the_arms_environment_and_the_terminals_own_variables() {
        let inherited = [
            ("HOME", "/Users/example"),
            ("ANTHROPIC_MODEL", "sonnet"),
            ("PATH", "/usr/bin"),
            ("GIT_DIR", "/repos/api/.git"),
            ("TERM", "dumb"),
        ];
        let inherited = inherited.map(|(name, value)| (name.to_string(), value.into()));
        let own = vec![("PATH".to_string(), "/opt/homebrew/bin".into())];
        let lines: Vec<String> = environment(inherited.into_iter(), own, "pt_PT.UTF-8".to_string())
            .iter()
            .map(|(name, value)| format!("{name}={}", value.to_string_lossy()))
            .collect();
        let version = format!("TERM_PROGRAM_VERSION={VERSION}");
        assert_eq!(
            lines,
            [
                "ANTHROPIC_MODEL=sonnet",
                "COLORTERM=truecolor",
                "HOME=/Users/example",
                "LANG=pt_PT.UTF-8",
                "PATH=/opt/homebrew/bin",
                "TERM=xterm-256color",
                "TERM_PROGRAM=tako",
                version.as_str(),
            ]
        );
    }

    #[test]
    fn a_language_the_arm_already_has_stays() {
        let inherited = [(LANGUAGE.to_string(), "C".into())];
        let shown = environment(inherited.into_iter(), Vec::new(), "pt_PT.UTF-8".to_string());
        assert_eq!(shown[LANGUAGE], "C");
    }

    #[test]
    fn a_process_that_leads_no_session_is_never_ended() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let mark = ProcessMark::of(child.id(), look_up).unwrap();
        assert!(lost_session(mark).is_none());
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
