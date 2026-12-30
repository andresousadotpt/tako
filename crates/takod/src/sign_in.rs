use std::path::PathBuf;
use std::sync::{Arc, Weak};

use tako_platform::pty::{PtyCommand, StartAs};
use tako_protocol::RpcError;
use tako_protocol::terminal::{GridSize, Terminal, TerminalExit};
use tako_protocol::types::SessionId;

use crate::agent_methods;
use crate::agents::start::StartPlan;
use crate::arm_methods;
use crate::arm_terminal::environment_with;
use crate::daemon::Daemon;
use crate::terminal_methods::{listener, reserve, start_program};
use crate::terminals::{Change, Leftovers, Listener, Origin, Start};

pub async fn open(
    daemon: &Arc<Daemon>,
    session: SessionId,
    size: GridSize,
    agent: &str,
) -> Result<Terminal, RpcError> {
    let profile = daemon
        .agents()
        .profile(agent)
        .ok_or_else(|| RpcError::not_found("agent", agent))?;
    if profile.sign_in.is_empty() {
        return Err(RpcError::invalid_params("agent"));
    }
    let plan = arm_methods::plan(daemon, agent).await?;
    let place = reserve(daemon)?;
    let folder = daemon.config().home.clone();
    let origin = Origin {
        session: session.clone(),
        folder: folder.clone(),
        cli: None,
    };
    let program = program(profile.shown_name, plan, &profile.sign_in, folder);
    let opened = start_program(daemon, size, program).await?;
    let shown = listener(daemon, place.terminal(), session, None);
    let listener = when_you_sign_in(daemon, agent.to_string(), shown);
    Ok(place.take(origin, opened, listener))
}

fn program(title: String, plan: StartPlan, sign_in: &[String], folder: PathBuf) -> Start {
    let args = plan.args.iter().chain(sign_in).cloned().collect();
    Start {
        title,
        command: PtyCommand {
            program: plan.program,
            start_as: StartAs::Program { args },
            folder,
            env: environment_with(plan.env),
        },
        leftovers: Leftovers::End,
    }
}

fn when_you_sign_in(daemon: &Arc<Daemon>, agent: String, then: Listener) -> Listener {
    let daemon: Weak<Daemon> = Arc::downgrade(daemon);
    let runtime = tokio::runtime::Handle::current();
    Box::new(move |change| {
        if let (Change::Ended(TerminalExit::Code(0)), Some(daemon)) = (change, daemon.upgrade()) {
            let _inside = runtime.enter();
            note_signed_in(&daemon, &agent);
        }
        then(change);
    })
}

pub fn note_signed_out(daemon: &Arc<Daemon>, agent: &str) {
    if daemon.agents().note_signed_out(agent) {
        announce(daemon, agent);
    }
}

pub fn note_signed_in(daemon: &Arc<Daemon>, agent: &str) {
    if daemon.agents().note_signed_in(agent) {
        announce(daemon, agent);
    }
}

fn announce(daemon: &Arc<Daemon>, agent: &str) {
    let (daemon, agent) = (Arc::clone(daemon), agent.to_string());
    tokio::spawn(async move { agent_methods::announce(&daemon, &agent).await });
}
