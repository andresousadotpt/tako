use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::loop_file::LoopEntry;
use tako_protocol::task::{Plan, PlanChangedReason, PlanState, TaskId};
use tako_protocol::types::SessionId;

use super::cast::{Cast, folders_of};
use super::choice::picked_for_this_task;
use super::record::TaskRun;
use super::run::RunState;
use super::runner;
use super::start::{Beginning, EVERY_ARM_IS_OFF, PlanRows, pick};
use crate::arm_file_methods::read_definitions;
use crate::daemon::Daemon;
use crate::definitions::Places;
use crate::session_methods::identify_folders_of;
use crate::{arm_methods, tasks};

pub async fn change_loop(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    task: &TaskId,
    name: &str,
) -> Result<(), RpcError> {
    let (run, plan) = not_started(daemon, session, task)?;
    let file = daemon.session_file(session)?;
    let identified = identify_folders_of(daemon, &file).await?;
    let first = run.places.first().map(|(repo, _)| repo);
    let mut folders = folders_of(&identified, first);
    folders.retain(|(_, repo)| run.place_in(repo).is_some());
    let paths = folders.iter().map(|(folder, _)| folder.clone()).collect();
    let loops = read_definitions(daemon, paths, Places::read_loops).await?;
    let cast = Cast::read(daemon, session, &folders).await?;
    let choice = picked_for_this_task(plan.loop_choice, name);
    let picked = pick(&loops, &cast, choice.clone())?;
    let beginning = Beginning {
        session,
        agent: &run.agent,
        file: &file,
        folders: &folders,
        cast: &cast,
        picked: &picked,
    };
    let new_plan = Plan {
        revision: plan.revision,
        ..beginning.plan(daemon, &choice)
    };
    let new_run = beginning.run(task.clone(), run.prompt, run.places);
    tasks::set_plan(daemon, session, task, new_plan)?;
    daemon.runs().put(new_run, &daemon.secret_values());
    let old_arms = run.arms.into_iter().map(|arm| arm.arm).collect::<Vec<_>>();
    arm_methods::stop_arms(daemon, &old_arms).await;
    runner::begin_again(daemon, session, &cast).await
}

pub async fn refuse_if_every_arm_is_off(
    daemon: &Arc<Daemon>,
    session: &SessionId,
) -> Result<(), RpcError> {
    let Some(run) = daemon.runs().get(session) else {
        return Ok(());
    };
    let cast = runner::cast_with_every_file(daemon, &run).await?;
    let mut to_come = run
        .run
        .entries
        .iter()
        .skip(run.run.at)
        .filter_map(|entry| match entry {
            LoopEntry::Stage(stage) => Some(stage),
            LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
        })
        .peekable();
    if to_come.peek().is_some() && !to_come.any(|stage| cast.plays(stage)) {
        return Err(RpcError::invalid_request(EVERY_ARM_IS_OFF));
    }
    Ok(())
}

pub async fn show_which_arms_are_off(daemon: &Arc<Daemon>) {
    for session in daemon.runs().sessions() {
        if let Err(error) = show_arms_of(daemon, &session).await {
            tracing::warn!(error = error.message, %session, "can't show which arms are off");
        }
    }
}

async fn show_arms_of(daemon: &Arc<Daemon>, session: &SessionId) -> Result<(), RpcError> {
    let Some(run) = daemon.runs().get(session) else {
        return Ok(());
    };
    if not_started(daemon, session, &run.task).is_err() {
        return Ok(());
    }
    let file = daemon.session_file(session)?;
    let cast = runner::cast_with_every_file(daemon, &run).await?;
    let stages = run.run.entries.iter().filter_map(|entry| match entry {
        LoopEntry::Stage(stage) => Some(stage),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
    });
    let arms = PlanRows {
        file: &file,
        cast: &cast,
        model: run.model.clone(),
    }
    .of(daemon, stages);
    tasks::set_plan_arms(daemon, session, &run.task, arms)?;
    tasks::show_run(daemon, session);
    Ok(())
}

fn not_started(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
) -> Result<(TaskRun, Plan), RpcError> {
    let run = daemon.runs().get(session).filter(|run| run.task == *task);
    let run = run.ok_or_else(|| RpcError::not_found("task", &task.0))?;
    let plan = daemon.task(session).and_then(|task| task.plan);
    plan.filter(|plan| plan.state != PlanState::Approved)
        .filter(|_| run.run.state != RunState::Done)
        .map(|plan| (run, plan))
        .ok_or_else(|| RpcError::plan_changed(PlanChangedReason::State))
}
