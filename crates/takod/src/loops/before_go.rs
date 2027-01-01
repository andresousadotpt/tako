use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::loop_file::{LoopEntry, LoopStage};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    Intent, LoopChoice, Plan, PlanChange, PlanChangedReason, PlanState, TaskId,
};
use tako_protocol::types::SessionId;

use super::cast::{Cast, folders_of};
use super::choice::picked_for_this_task;
use super::for_task::{ForThisTask, PickedBy, Spot};
use super::record::TaskRun;
use super::run::RunState;
use super::runner;
use super::start::{
    Beginning, EVERY_ARM_IS_OFF, PlanRows, capitalized, learns, loop_auto_picks, pick, teaches_you,
};
use crate::arm_file_methods::read_definitions;
use crate::daemon::Daemon;
use crate::definitions::Places;
use crate::definitions::loop_file::Loop;
use crate::learning::asks_after_a_session;
use crate::learning_session::{self, LearningRun};
use crate::session_methods::identify_folders_of;
use crate::{arm_methods, tasks};

const NO_LOOP_FOR_IT: &str = "No loop is for this. Pick another one.";

pub async fn change_loop(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    task: &TaskId,
    name: &str,
) -> Result<(), RpcError> {
    let (run, plan) = not_started(daemon, session, task)?;
    let choice = picked_for_this_task(plan.loop_choice.clone(), name);
    let for_task = run.for_task.clone().in_another_loop(PickedBy::You);
    run_another(daemon, (run, plan), choice, for_task).await
}

pub async fn change_intent(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    task: &TaskId,
    intent: Intent,
) -> Result<(), RpcError> {
    let (run, plan) = not_started(daemon, session, task)?;
    let mut for_task = run.for_task.clone();
    for_task.you_set_the_intent(intent);
    if for_task.picked_by == PickedBy::You {
        return change_task(daemon, session, task, |own| *own = for_task).await;
    }
    let loops = loops_of(daemon, &run).await?;
    let from = &daemon.config().auto_picks_from;
    let picked = loop_auto_picks(&loops, from, intent)
        .ok_or_else(|| RpcError::invalid_request(NO_LOOP_FOR_IT))?;
    if picked.name == plan.loop_choice.runs {
        return change_task(daemon, session, task, |own| *own = for_task).await;
    }
    let choice = LoopChoice {
        runs: picked.name,
        ..plan.loop_choice.clone()
    };
    let for_task = for_task.in_another_loop(PickedBy::Auto);
    run_another(daemon, (run, plan), choice, for_task).await
}

pub async fn change_task(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    task: &TaskId,
    change: impl FnOnce(&mut ForThisTask),
) -> Result<(), RpcError> {
    not_started(daemon, session, task)?;
    let found = daemon.change_run(session, |run| {
        change(&mut run.for_task);
        run.for_task.found.clone()
    });
    if let Some(found) = found {
        tasks::set_found(daemon, session, task, found)?;
    }
    show_arms_of(daemon, session).await
}

pub async fn try_again(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    task: &TaskId,
) -> Result<(), RpcError> {
    let (run, _) = not_started(daemon, session, task)?;
    runner::plan_again(daemon, &run).await
}

pub async fn change_steps(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    task: &TaskId,
    change: PlanChange,
) -> Result<(), RpcError> {
    tasks::change_plan(daemon, session, task, change)?;
    match not_started(daemon, session, task) {
        Ok((run, _)) if run.has_stopped_in_the_plan() => {
            runner::go_on_with_your_steps(daemon, &run).await
        }
        _ => Ok(()),
    }
}

pub fn spot(
    daemon: &Daemon,
    session: &SessionId,
    task: &TaskId,
    stage: &str,
    arm: String,
) -> Result<Spot, RpcError> {
    let (run, _) = not_started(daemon, session, task)?;
    let is_named = |entry: &LoopStage| capitalized(&entry.name) == stage;
    let found = stages_of(&run).find(|entry| is_named(entry));
    let found = found.ok_or_else(|| RpcError::not_found("stage", stage))?;
    let spot = Spot::of(found, &arm);
    let has_started = run.arms_of(&spot.stage).any(|own| own.name == spot.arm);
    if has_started {
        return Err(RpcError::plan_changed(PlanChangedReason::ArmStarted));
    }
    Ok(spot)
}

async fn loops_of(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<Places<Loop>, RpcError> {
    let file = daemon.session_file(&run.session)?;
    let folder = |(repo, _): &(RepoId, _)| Some(file.folder_of(repo)?.to_path_buf());
    let paths = run.places.iter().filter_map(folder).collect();
    read_definitions(daemon, paths, Places::read_loops).await
}

async fn run_another(
    daemon: &Arc<Daemon>,
    (run, plan): (TaskRun, Plan),
    choice: LoopChoice,
    for_task: ForThisTask,
) -> Result<(), RpcError> {
    let (session, task) = (&run.session.clone(), &run.task.clone());
    let file = daemon.session_file(session)?;
    let identified = identify_folders_of(daemon, &file).await?;
    let first = run.places.first().map(|(repo, _)| repo);
    let mut folders = folders_of(&identified, first);
    folders.retain(|(_, repo)| run.place_in(repo).is_some());
    let loops = loops_of(daemon, &run).await?;
    let cast = Cast::read(daemon, session, &folders).await?;
    let cast = cast.for_task(for_task.clone());
    let picked = pick(&loops, &cast, choice.clone())?;
    let beginning = Beginning {
        session,
        agent: &run.agent,
        file: &file,
        folders: &folders,
        cast: &cast,
        picked: &picked,
        for_task: &for_task,
        dial: run.learning.dial,
        has_a_retro: asks_after_a_session(daemon),
    };
    let new_plan = Plan {
        revision: plan.revision,
        ..beginning.plan(daemon, &choice)
    };
    let learn = run.learns.as_ref().filter(|_| teaches_you(&picked));
    let learn = learn.map(LearningRun::picked_again);
    let dial = run.learning.dial;
    let learns = learns(daemon, learn, &picked, dial, &run.prompt, &folders)?;
    let new_run = beginning.run(task.clone(), run.prompt, run.places, learns);
    learning_session::stays_out_of_pull_requests(daemon, &new_run);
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
    show_arms(daemon, &run).await
}

pub(super) async fn show_arms(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<(), RpcError> {
    let session = &run.session;
    let file = daemon.session_file(session)?;
    let cast = runner::cast_with_every_file(daemon, run).await?;
    let arms = PlanRows {
        file: &file,
        cast: &cast,
        model: run.model.clone(),
        for_task: &run.for_task,
    }
    .of(daemon, stages_of(run));
    tasks::set_plan_arms(daemon, session, &run.task, arms)?;
    tasks::show_run(daemon, session);
    Ok(())
}

fn stages_of(run: &TaskRun) -> impl Iterator<Item = &LoopStage> {
    run.run.entries.iter().filter_map(|entry| match entry {
        LoopEntry::Stage(stage) => Some(stage),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
    })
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
