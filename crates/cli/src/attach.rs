use std::ffi::OsString;
use std::io;
use std::process::{Command, ExitStatus};

use tako_protocol::agent::{Agent, shown_name};
use tako_protocol::arm::ArmId;
use tako_protocol::attach::ArmAttachResult;
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::rule::NotTrustedData;
use tako_protocol::session::{ArmState, SessionArm};
use tako_protocol::types::{Empty, SessionId};
use tako_protocol::{CallError, Client, code};

use crate::Cli;
use crate::connect::{connect, say_hello};
use crate::failure::Failure;
use crate::interrupts::IgnoredInterrupts;

pub fn attach(cli: &mut Cli, session: OsString, arm: Option<OsString>) -> Result<(), Failure> {
    let session = SessionId(session.to_string_lossy().into_owned());
    let client = connect(cli)?;
    say_hello(&client)?;
    let arms = client.get_session(&session)?.arms;
    let agents = client.list_agents()?.agents;
    let chosen = match arm {
        Some(name) => named_arm(&session, &name.to_string_lossy(), &arms, &agents)?,
        None => pick_arm(cli, &session, &arms, &agents)?,
    };
    let command = client
        .attach_arm(&chosen.arm)
        .map_err(|error| refusal(error, RepoOrFolder::of(Some(&chosen.repo))))?;
    writeln!(cli.output, "{}", notice(shown_name(&agents, &chosen.agent)))?;
    if let Some(note) = &command.note {
        writeln!(cli.output, "{note}")?;
    }
    cli.output.flush()?;
    let ran = run_in_terminal(&client, &chosen.arm, &command);
    let detached = client.detach_arm(&chosen.arm);
    finish(&command, ran, detached)
}

pub fn notice(agent: &str) -> String {
    format!(
        "tako's permission rules don't apply in the CLI. {agent} uses its own. The CLI doesn't get tako's MCP server. When you exit it, the arm goes back to tako."
    )
}

fn refusal(error: CallError, own: RepoOrFolder) -> Failure {
    match not_trusted(&error) {
        Some(NotTrustedData { arm: Some(arm), .. }) => Failure::new(format!(
            "The config in {arm}'s worktree isn't what you trusted. It can run commands in the CLI, so review it first. Open the session in tako to do that."
        )),
        Some(NotTrustedData { folder, arm: None }) => Failure::new(format!(
            "{} isn't trusted in tako. Its files can run commands in the CLI, so review the {} first. Open the session in tako to do that.",
            folder.display(),
            own.word()
        )),
        None => error.into(),
    }
}

fn not_trusted(error: &CallError) -> Option<NotTrustedData> {
    match error {
        CallError::Rpc(error) if error.code == code::NOT_TRUSTED => error.data_as(),
        _ => None,
    }
}

fn named_arm<'a>(
    session: &SessionId,
    name: &str,
    arms: &'a [SessionArm],
    agents: &[Agent],
) -> Result<&'a SessionArm, Failure> {
    if let Some(exact) = arms.iter().find(|arm| arm.arm.0 == name) {
        return Ok(exact);
    }
    let fitting: Vec<&SessionArm> = arms
        .iter()
        .filter(|arm| without_number(&arm.arm) == Some(name))
        .collect();
    match fitting.as_slice() {
        [only] => Ok(only),
        _ if arms.is_empty() => Err(no_arms(session)),
        [] => Err(Failure::new(format!(
            "{session} has no arm named {name}. Its arms:\n{}",
            listed(arms.iter(), agents)
        ))),
        several => Err(Failure::new(format!(
            "{name} fits {} arms in {session}. Name one of them:\n{}",
            several.len(),
            listed(several.iter().copied(), agents)
        ))),
    }
}

fn without_number(arm: &ArmId) -> Option<&str> {
    let (name, number) = arm.0.rsplit_once('-')?;
    number.parse::<u64>().ok().map(|_| name)
}

fn listed<'a>(arms: impl Iterator<Item = &'a SessionArm>, agents: &[Agent]) -> String {
    let lines: Vec<String> = arms
        .map(|arm| format!("  {}", describe(arm, agents)))
        .collect();
    lines.join("\n")
}

fn no_arms(session: &SessionId) -> Failure {
    Failure::new(format!("{session} has no arms yet."))
}

fn pick_arm<'a>(
    cli: &mut Cli,
    session: &SessionId,
    arms: &'a [SessionArm],
    agents: &[Agent],
) -> Result<&'a SessionArm, Failure> {
    match arms {
        [] => Err(no_arms(session)),
        [only] => Ok(only),
        several => ask_for_arm(cli, several, agents),
    }
}

fn ask_for_arm<'a>(
    cli: &mut Cli,
    arms: &'a [SessionArm],
    agents: &[Agent],
) -> Result<&'a SessionArm, Failure> {
    for (number, arm) in arms.iter().enumerate() {
        writeln!(cli.output, "{}. {}", number + 1, describe(arm, agents))?;
    }
    write!(cli.output, "Arm to open: ")?;
    cli.output.flush()?;
    let mut answer = String::new();
    cli.input.read_line(&mut answer)?;
    answer
        .trim()
        .parse::<usize>()
        .ok()
        .and_then(|number| number.checked_sub(1))
        .and_then(|index| arms.get(index))
        .ok_or_else(|| Failure::new(format!("Type a number from 1 to {}.", arms.len())))
}

fn describe(arm: &SessionArm, agents: &[Agent]) -> String {
    let state = match arm.state {
        ArmState::Running => "running",
        ArmState::Attached => "open in its CLI",
        ArmState::Failed => "failed",
        ArmState::Stopped => "stopped",
    };
    format!("{} ({}, {state})", arm.arm, shown_name(agents, &arm.agent))
}

fn run_in_terminal(
    client: &Client,
    arm: &ArmId,
    command: &ArmAttachResult,
) -> io::Result<ExitStatus> {
    let _ignored = IgnoredInterrupts::new();
    let mut agent_cli = Command::new(&command.command)
        .args(&command.args)
        .current_dir(&command.folder)
        .envs(&command.env)
        .spawn()?;
    let _ = client.arm_cli_started(arm, agent_cli.id());
    agent_cli.wait()
}

fn finish(
    command: &ArmAttachResult,
    ran: io::Result<ExitStatus>,
    detached: Result<Empty, CallError>,
) -> Result<(), Failure> {
    ran.map_err(|error| {
        Failure::new(format!("Can't run {}: {error}.", command.command.display()))
    })?;
    match detached {
        Err(error) if !takod_stopped(&error) => Err(error.into()),
        Ok(_) | Err(_) => Ok(()),
    }
}

fn takod_stopped(error: &CallError) -> bool {
    matches!(error, CallError::Closed | CallError::Io(_))
}
