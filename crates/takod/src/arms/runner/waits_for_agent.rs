use std::sync::Arc;

use tako_protocol::arm::ArmParams;
use tako_protocol::method;
use tokio::sync::oneshot;

use super::{ArmSpec, end_arm, forget_arm};
use crate::agents::start::StartPlan;
use crate::arms::failure::Failure;
use crate::arms::{Command, Commands, StopKind, drain, temp, workplace};
use crate::daemon::Daemon;
use crate::daemon::arm_records::WayBack;
use crate::loops;
use crate::loops::record::RunArmState;
use crate::{agent_fetch, arm_methods};

pub enum Waited {
    CanStart(StartPlan),
    Stopped,
}

pub async fn until_it_can_start(
    daemon: &Arc<Daemon>,
    spec: &ArmSpec,
    commands: &mut Commands,
) -> Result<Waited, Failure> {
    if let Some(plan) = &spec.plan {
        return Ok(Waited::CanStart(plan.clone()));
    }
    daemon.arm_waits_for_fetch(&spec.arm, true);
    let waited = until_fetched_or_stopped(daemon, spec, commands).await;
    daemon.arm_waits_for_fetch(&spec.arm, false);
    match waited? {
        Some(stop) => {
            stop_before_it_starts(daemon, spec, stop);
            Ok(Waited::Stopped)
        }
        None => {
            let plan = arm_methods::plan(daemon, &spec.agent).await?;
            Ok(Waited::CanStart(plan))
        }
    }
}

async fn until_fetched_or_stopped(
    daemon: &Arc<Daemon>,
    spec: &ArmSpec,
    commands: &mut Commands,
) -> Result<Option<Command>, Failure> {
    let fetching = agent_fetch::until_fetched(daemon, &spec.agent);
    tokio::pin!(fetching);
    let mut for_later = Vec::new();
    let fetched = loop {
        tokio::select! {
            fetched = &mut fetching => break fetched,
            command = commands.recv() => match command {
                None => break Ok(()),
                Some(stop @ Command::Stop(..)) => return Ok(Some(stop)),
                Some(Command::Attach(done)) => {
                    let _ = done.send(false);
                }
                Some(Command::SetMode(mode, answers_now)) => {
                    drop(answers_now);
                    for_later.push(Command::SetMode(mode, oneshot::channel().0));
                }
                Some(command) => for_later.push(command),
            },
        }
    };
    for command in for_later {
        let _ = daemon.arms().send(&spec.arm, command);
    }
    fetched?;
    Ok(None)
}

fn stop_before_it_starts(daemon: &Arc<Daemon>, spec: &ArmSpec, stop: Command) {
    let Command::Stop(kind, done) = stop else {
        return;
    };
    temp::remove(&spec.temp);
    match kind {
        StopKind::Restart => {
            daemon.mcp().tokens().end_arm(&spec.arm);
            if daemon.arm_restarts(&spec.arm, WayBack::default()) {
                drain(daemon, &spec.agent);
            }
        }
        StopKind::Quit => {
            forget_arm(daemon, &spec.arm);
        }
        StopKind::Arm | StopKind::Attach | StopKind::BotRunEnds => end_arm(daemon, spec),
    }
    if kind == StopKind::Arm {
        workplace::forget_agent_session(daemon, &spec.arm);
        loops::runner::arm_ended(daemon, &spec.arm, RunArmState::Stopped);
    }
    if kind != StopKind::Restart {
        let arm = spec.arm.clone();
        daemon.notify_apps(method::ARM_STOPPED, ArmParams { arm });
    }
    let _ = done.send(());
}
