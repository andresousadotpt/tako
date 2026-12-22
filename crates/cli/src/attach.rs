use std::ffi::OsString;
use std::io;
use std::process::{Command, ExitStatus};

use tako_protocol::CallError;
use tako_protocol::agent::{Agent, shown_name};
use tako_protocol::attach::ArmAttachResult;
use tako_protocol::session::{ArmState, SessionArm};
use tako_protocol::types::{Empty, SessionId};

use crate::Cli;
use crate::connect::{connect, say_hello};
use crate::failure::Failure;
use crate::interrupts::IgnoredInterrupts;

pub fn attach(cli: &mut Cli, session: OsString) -> Result<(), Failure> {
    let session = SessionId(session.to_string_lossy().into_owned());
    let client = connect(cli)?;
    say_hello(&client)?;
    let arms = client.get_session(&session)?.arms;
    let agents = client.list_agents()?.agents;
    let chosen = pick_arm(cli, &session, &arms, &agents)?;
    let command = client.attach_arm(&chosen.arm)?;
    writeln!(cli.output, "{}", notice(shown_name(&agents, &chosen.agent)))?;
    if let Some(note) = &command.note {
        writeln!(cli.output, "{note}")?;
    }
    cli.output.flush()?;
    let ran = run_in_terminal(&command);
    let detached = client.detach_arm(&chosen.arm);
    finish(&command, ran, detached)
}

pub fn notice(agent: &str) -> String {
    format!(
        "{agent}'s CLI doesn't get tako's MCP server. When you exit it, the arm goes back to tako."
    )
}

fn pick_arm<'a>(
    cli: &mut Cli,
    session: &SessionId,
    arms: &'a [SessionArm],
    agents: &[Agent],
) -> Result<&'a SessionArm, Failure> {
    match arms {
        [] => Err(Failure::new(format!("{session} has no arms yet."))),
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

fn run_in_terminal(command: &ArmAttachResult) -> io::Result<ExitStatus> {
    let _ignored = IgnoredInterrupts::new();
    Command::new(&command.command)
        .args(&command.args)
        .current_dir(&command.folder)
        .envs(&command.env)
        .status()
}

fn finish(
    command: &ArmAttachResult,
    ran: io::Result<ExitStatus>,
    detached: Result<Empty, CallError>,
) -> Result<(), Failure> {
    ran.map_err(|error| {
        Failure::new(format!("Can't run {}: {error}.", command.command.display()))
    })?;
    detached?;
    Ok(())
}
