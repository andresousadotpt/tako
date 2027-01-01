use std::sync::Arc;

use serde_json::{Value, json};
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::blank::BlankReply;
use tako_protocol::loop_file::{LoopEntry, LoopStage, StageRuns};
use tako_protocol::model::{ModelSetting, ModelSource};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{Step, StepId, StepState, TaskId};
use tako_protocol::types::SessionId;

use super::cache_warm::{self, CacheWarm, SameStart};
use super::cast::{Cast, Part};
use super::changes::{self, Diffs, names_for};
use super::for_task::ForThisTask;
use super::handoff::Handoff;
use super::prompt::{self, ArmPrompt, Given};
use super::record::{RunArm, RunArmState, TaskRun, WaitingArm};
use super::run::{Next, RunState, StageEnd, Stopped};
use super::stakes;
use crate::arm_methods::{self, Joined, NewArm};
use crate::arms;
use crate::arms::other_folder::OtherFolder;
use crate::attach_methods::arm_record;
use crate::bots;
use crate::comeback_methods;
use crate::daemon::Daemon;
use crate::definitions::arm::Arm;
use crate::learning;
use crate::learning_session::{self, CodeGoes, ForAnArm};
use crate::model_settings::Levels;
use crate::tasks;
use crate::worktrees::handoffs;

const AGENT_MESSAGE: &str = "agent_message_chunk";
const NOBODY_READS_IT: &str =
    "No arm comes next, so nobody reads what you wrote. Clear it, then continue.";

const WRITE_YOUR_PART: &str = "Write your part or hand it back first.";
const ANSWER_OR_SKIP: &str = "Answer the question first, or skip it.";
const NO_SOURCE: &str =
    "No source shows this idea, so the loop can't go on. Start with another one.";

pub async fn begin_again(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    cast: &Cast,
) -> Result<(), RpcError> {
    let next = change(daemon, session, |run| {
        run.run.start(|stage| cast.plays(stage))
    });
    advance(daemon, session, cast, next).await
}

pub async fn plan_again(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<(), RpcError> {
    let session = &run.session;
    let cast = cast_with_every_file(daemon, run).await?;
    tasks::write_the_plan_again(daemon, session, &run.task)?;
    let next = change(daemon, session, TaskRun::plan_again);
    let started = advance(daemon, session, &cast, next).await;
    if started.is_err() {
        tasks::stop_the_plan(daemon, session, &run.task);
    }
    started
}

pub async fn go_on_with_your_steps(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<(), RpcError> {
    let cast = cast_with_every_file(daemon, run).await?;
    let next = change(daemon, &run.session, |run| {
        run.run.leave_the_stage(|stage| cast.plays(stage))
    });
    advance(daemon, &run.session, &cast, next).await
}

pub async fn begin(daemon: &Arc<Daemon>, run: TaskRun, cast: Cast) -> Result<ArmId, RpcError> {
    let session = run.session.clone();
    daemon.runs().put(run, &daemon.secret_values());
    let (own_daemon, own_session) = (Arc::clone(daemon), session.clone());
    tokio::spawn(async move {
        learning::items_follow_the_code(&own_daemon, &own_session).await;
    });
    let next = change(daemon, &session, |run| {
        run.run.start(|stage| cast.plays(stage))
    });
    let started = advance(daemon, &session, &cast, next).await;
    let first = daemon
        .runs()
        .get(&session)
        .and_then(|run| Some(run.arms.first()?.arm.clone()));
    match (first, started) {
        (Some(first), _) => Ok(first),
        (None, Err(error)) => {
            daemon.runs().forget(&session);
            Err(error)
        }
        (None, Ok(())) => Err(RpcError::internal("The loop started no arm.")),
    }
}

pub fn waits_for_go(daemon: &Daemon, session: &SessionId, task: &TaskId) -> bool {
    let run = daemon.runs().get(session).filter(|run| run.task == *task);
    run.is_some_and(|run| run.run.state == RunState::WaitsForGo)
}

pub async fn go_on(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    task: &TaskId,
    words: Option<&str>,
) -> Result<(), RpcError> {
    let run = daemon.runs().get(session).filter(|run| run.task == *task);
    let run = run.ok_or_else(|| RpcError::not_found("task", &task.0))?;
    match run.run.state {
        RunState::Running | RunState::Done => {
            return Err(RpcError::invalid_request("This loop doesn't wait for you."));
        }
        RunState::WaitsForYourPart if learning_session::says_there_is_none(&run) => {
            return learning_session::answer_your_part(daemon, &run, BlankReply::GoOn).await;
        }
        RunState::WaitsForYourPart if run.learning.a_part_is_yours => {
            return Err(RpcError::invalid_request(WRITE_YOUR_PART));
        }
        RunState::WaitsForYourPart => {
            return Err(RpcError::invalid_request(ANSWER_OR_SKIP));
        }
        RunState::Stopped {
            why: Stopped::NoSource,
        } => return Err(RpcError::invalid_request(NO_SOURCE)),
        _ => {}
    }
    let cast = cast_of(daemon, &run).await?;
    let words = words.map(str::trim).filter(|words| !words.is_empty());
    if words.is_some() && !an_arm_comes_after_the_gate(&run, &cast) {
        return Err(RpcError::invalid_request(NOBODY_READS_IT));
    }
    let next = change(daemon, session, |run| {
        let next = run.run.go_on(|stage| cast.plays(stage));
        if let (Next::Start(stage), Some(words)) = (&next, words) {
            run.takes_words(&stage.name, words);
        }
        next
    });
    advance(daemon, session, &cast, next).await
}

pub async fn goes_on_after_your_part(
    daemon: &Arc<Daemon>,
    answered: &TaskRun,
) -> Result<(), RpcError> {
    let session = &answered.session;
    let cast = cast_of(daemon, answered).await?;
    let next = daemon.change_run(session, |run| {
        if !run.is_at_the_same_entry_as(answered) {
            return None;
        }
        run.learning.a_part_is_yours = false;
        let waits = run.run.state == RunState::WaitsForYourPart;
        waits.then(|| change_now(run, |run| run.run.go_on(|stage| cast.plays(stage))))
    });
    match next.flatten() {
        Some(next) => advance(daemon, session, &cast, next).await,
        None => Ok(()),
    }
}

pub async fn gives_your_part_to(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    arm: &ArmId,
    text: String,
) -> Result<(), RpcError> {
    tell(daemon, session, arm, text).await?;
    daemon.change_run(session, |run| {
        run.learning.a_part_is_yours = false;
        run.run.waits_no_more_for_your_part();
        if let Some(arm) = run.arm_mut(arm) {
            arm.state = RunArmState::Working;
        }
    });
    Ok(())
}

fn an_arm_comes_after_the_gate(run: &TaskRun, cast: &Cast) -> bool {
    let is_at_a_gate = matches!(run.run.state, RunState::WaitsForYou { .. });
    let next = run.run.clone().go_on(|stage| cast.plays(stage));
    is_at_a_gate && matches!(next, Next::Start(_))
}

pub fn arm_ended(daemon: &Arc<Daemon>, arm: &ArmId, how: RunArmState) {
    if bots::run::arm_ended(daemon, arm, how) {
        return;
    }
    if learning::coach_ended(daemon, arm, how) || learning::scribe_ended(daemon, arm, how) {
        return;
    }
    let Some(session) = daemon.runs().session_of(arm) else {
        return;
    };
    if how == RunArmState::Done && daemon.arms().has_a_prompt(arm) {
        return;
    }
    let was_working = daemon
        .runs()
        .get(&session)
        .and_then(|run| Some(run.arm(arm)?.state == RunArmState::Working));
    if was_working != Some(true) {
        return;
    }
    let handoff = (how == RunArmState::Done).then(|| read_handoff(daemon, &session, arm));
    let (daemon, arm) = (Arc::clone(daemon), arm.clone());
    tokio::spawn(async move {
        let takes_another = how == RunArmState::Done && end_step(&daemon, &session, &arm);
        daemon.change_run(&session, |run| {
            if let Some(ended) = run.arm_mut(&arm) {
                ended.ended(how, handoff);
            }
        });
        if takes_another && give_next_step(&daemon, &session, &arm).await {
            return;
        }
        let went_on = after_an_arm(&daemon, &session).await;
        bots::run::loop_moved(&daemon, &session, went_on.as_ref().err());
        if let Err(error) = went_on {
            tracing::warn!(error = error.message, %session, "a loop can't go on");
        }
    });
}

async fn after_an_arm(daemon: &Arc<Daemon>, session: &SessionId) -> Result<(), RpcError> {
    let Some(run) = daemon.runs().get(session) else {
        return Ok(());
    };
    let cast = cast_of(daemon, &run).await?;
    match after_the_stage(daemon, session, &cast) {
        Some(next) => advance(daemon, session, &cast, next).await,
        None => Ok(()),
    }
}

async fn cast_of(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<Cast, RpcError> {
    let changed = changes::changed_files(daemon, run).await;
    let run = &stakes::go_up_with(daemon, run, &changed).await;
    let cast = cast_with_every_file(daemon, run).await?;
    Ok(cast.after(changed))
}

pub async fn has_an_arm(daemon: &Arc<Daemon>, run: &TaskRun, name: &str) -> bool {
    let cast = cast_with_every_file(daemon, run).await;
    cast.is_ok_and(|cast| cast.arm_named(name).is_some())
}

pub(super) async fn cast_with_every_file(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
) -> Result<Cast, RpcError> {
    let file = daemon.session_file(&run.session)?;
    let folders: Vec<_> = run
        .places
        .iter()
        .filter_map(|(repo, _)| Some((file.folder_of(repo)?.to_path_buf(), repo.clone())))
        .collect();
    let cast = Cast::read(daemon, &run.session, &folders).await?;
    Ok(cast.in_run(run))
}

fn change(daemon: &Daemon, session: &SessionId, change: impl FnOnce(&mut TaskRun) -> Next) -> Next {
    let next = daemon.change_run(session, |run| change_now(run, change));
    next.unwrap_or(Next::Wait)
}

fn change_now(run: &mut TaskRun, change: impl FnOnce(&mut TaskRun) -> Next) -> Next {
    run.run.goes_straight_to = learning_session::straight_to(run).map(str::to_string);
    let next = change(run);
    run.goes_to(&next);
    next
}

fn after_the_stage(daemon: &Daemon, session: &SessionId, cast: &Cast) -> Option<Next> {
    daemon
        .change_run(session, |run| {
            if run.run.state != RunState::Running {
                return None;
            }
            if let Some(stage) = run.stage_with_room().cloned() {
                let next = Next::StartWaiting(stage);
                run.goes_to(&next);
                return Some(next);
            }
            let end = run.stage_end()?;
            run.run.goes_straight_to = learning_session::straight_to(run).map(str::to_string);
            let has_passed = end == StageEnd::Passed;
            let next = if has_passed
                && (run.learning.a_part_is_yours || learning_session::there_is_none(run))
            {
                run.run.wait_for_your_part()
            } else {
                run.run.stage_ended(end, |stage| cast.plays(stage))
            };
            run.goes_to(&next);
            Some(next)
        })
        .flatten()
}

async fn advance(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    first_cast: &Cast,
    mut next: Next,
) -> Result<(), RpcError> {
    let mut newer_cast = None;
    loop {
        learning::follow(daemon, session);
        let cast = newer_cast.as_ref().unwrap_or(first_cast);
        let started = match next {
            Next::Wait => return wait_for_you(daemon, session),
            Next::Start(stage) => start_stage(daemon, session, cast, &stage).await,
            Next::StartWaiting(stage) => start_waiting(daemon, session, cast, &stage).await,
            Next::SendBack { to, why } => send_back(daemon, session, cast, &to, &why).await,
        };
        daemon.change_run(session, |run| {
            run.is_starting = false;
            if let Err(failed) = &started {
                let arm = failed.arm.clone();
                let error = Some(failed.error.message.clone());
                let why = Stopped::ArmFailed { arm, error };
                run.run.state = RunState::Stopped { why };
            }
        });
        started.map_err(|failed| *failed.error)?;
        let Some(run) = daemon.runs().get(session).filter(TaskRun::can_go_on) else {
            return Ok(());
        };
        let cast = newer_cast.insert(cast_of(daemon, &run).await?);
        match after_the_stage(daemon, session, cast) {
            Some(then) => next = then,
            None => return Ok(()),
        }
    }
}

fn wait_for_you(daemon: &Daemon, session: &SessionId) -> Result<(), RpcError> {
    let Some(run) = daemon.runs().get(session) else {
        return Ok(());
    };
    if run.has_stopped_in_the_plan() {
        tasks::stop_the_plan(daemon, session, &run.task);
    }
    if run.run.state != RunState::WaitsForGo {
        return Ok(());
    }
    let was_to_have_steps = run.arms.iter().any(|arm| arm.writes_the_plan);
    tasks::plan_is_written(daemon, session, &run.task, was_to_have_steps)
}

struct CantStart {
    arm: String,
    error: Box<RpcError>,
}

async fn start_stage(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    cast: &Cast,
    stage: &LoopStage,
) -> Result<(), CantStart> {
    let Some(run) = daemon.runs().get(session) else {
        return Ok(());
    };
    if stage.runs == StageRuns::PerStep {
        learning::your_idea_is_a_step(daemon, session);
    }
    let roles = roles(daemon, &run, stage, cast.parts(stage));
    let waiting = roles.iter().filter_map(Role::waits).collect();
    daemon.change_run(session, |run| run.waiting = waiting);
    start_roles(daemon, session, stage, roles).await
}

async fn start_waiting(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    cast: &Cast,
    stage: &LoopStage,
) -> Result<(), CantStart> {
    let Some(run) = daemon.runs().get(session) else {
        return Ok(());
    };
    let mut roles = roles(daemon, &run, stage, cast.parts(stage));
    roles.retain(|role| role.waits().is_some_and(|own| run.waiting.contains(&own)));
    let still_there: Vec<_> = roles.iter().filter_map(Role::waits).collect();
    daemon.change_run(session, |run| {
        run.waiting.retain(|own| still_there.contains(own));
    });
    start_roles(daemon, session, stage, roles).await
}

async fn start_roles(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    stage: &LoopStage,
    roles: Vec<Role>,
) -> Result<(), CantStart> {
    let Some(run) = daemon.runs().get(session) else {
        return Ok(());
    };
    let diffs = changes::diffs_for(daemon, &run, &stage.name).await;
    let mut warm = CacheWarm::default();
    for role in roles {
        if let Some(own) = role.waits()
            && !takes_room(daemon, session, &own)
        {
            break;
        }
        let name = role.arm.shown();
        let start = same_start(&role.arm, stage, &run);
        if cache_warm::result_is_hidden(daemon, session) {
            warm.wait_for_the_first(daemon, &start).await;
        }
        let started = start_role(daemon, session, stage, role, &diffs)
            .await
            .map_err(|error| CantStart {
                arm: name,
                error: Box::new(error),
            })?;
        if let Some(arm) = started {
            warm.started(start, arm);
        }
    }
    daemon.change_run(session, |run| {
        run.leave_out_who_plays_no_more(&stage.name);
        if run.waiting.is_empty() {
            run.words_are_read(&stage.name);
        }
    });
    Ok(())
}

fn takes_room(daemon: &Daemon, session: &SessionId, own: &WaitingArm) -> bool {
    let taken = daemon.change_run(session, |run| run.takes_room(own));
    taken == Some(true)
}

struct Role {
    arm: Arm,
    repo: RepoId,
    own_step: Option<Step>,
}

fn roles(daemon: &Daemon, run: &TaskRun, stage: &LoopStage, parts: Vec<Part>) -> Vec<Role> {
    let steps = match stage.runs {
        StageRuns::PerStep => steps_to_try(daemon, run, stage),
        StageRuns::Once | StageRuns::PerRepo => Vec::new(),
    };
    if steps.is_empty() {
        let whole = |Part { arm, repo }| Role {
            arm,
            repo,
            own_step: None,
        };
        return parts.into_iter().map(whole).collect();
    }
    let of_a_step = |step: &Step| {
        let in_the_task = |repo: &RepoId| run.place_in(repo).is_some();
        let repo = step.repo.clone().filter(in_the_task);
        let role = |part: &Part| Role {
            arm: part.arm.clone(),
            repo: repo.clone().unwrap_or_else(|| part.repo.clone()),
            own_step: Some(step.clone()),
        };
        parts.iter().map(role).collect::<Vec<_>>()
    };
    steps.iter().flat_map(of_a_step).collect()
}

fn steps_to_try(daemon: &Daemon, run: &TaskRun, stage: &LoopStage) -> Vec<Step> {
    let plan = daemon.task(&run.session).and_then(|task| task.plan);
    let steps = plan.map(|plan| plan.steps).unwrap_or_default();
    let is_tried = |step: &Step| {
        run.arms_of(&stage.name)
            .any(|arm| arm.own_step.as_ref() == Some(&step.step))
    };
    let is_open = |step: &Step| match step.state {
        StepState::Waiting | StepState::Running => true,
        StepState::Done => is_tried(step),
        StepState::Skipped => false,
    };
    steps.into_iter().filter(is_open).collect()
}

async fn start_role(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    stage: &LoopStage,
    role: Role,
    diffs: &Diffs,
) -> Result<Option<ArmId>, RpcError> {
    let Some(run) = daemon.runs().get(session) else {
        return Ok(None);
    };
    let known = run
        .arms_of(&stage.name)
        .find(|arm| {
            let is_same_step = arm.own_step.as_ref() == role.own_step.as_ref().map(|own| &own.step);
            arm.name == role.arm.name && arm.repo == role.repo && is_same_step
        })
        .map(|arm| (arm.arm.clone(), arm.state));
    match known {
        Some((_, RunArmState::Working | RunArmState::Done)) => Ok(None),
        Some((arm, RunArmState::RunsAgain)) => {
            let handoffs = run.handoffs_before(&stage.name);
            let words = run.new_words_for(&stage.name);
            let text = prompt::runs_again(&ArmPrompt {
                handoffs: given(&handoffs),
                words_at_the_gate: words.as_deref(),
                says_if_it_passed: stage.on_fail.is_some(),
                changes_files: names_for(daemon, &diffs.of_the_task, &arm, role.works_in(&run)),
                steps_changed: diffs.of_each_step(role.works_in(&run)),
                ..ArmPrompt::default()
            });
            tell(daemon, session, &arm, text).await?;
            Ok(None)
        }
        Some((arm, RunArmState::SentBack)) => {
            let why = run.run.last_no.as_ref().map_or("", |no| no.why.as_str());
            tell(daemon, session, &arm, prompt::sent_back(why)).await?;
            Ok(None)
        }
        Some((arm, RunArmState::Failed | RunArmState::Stopped)) => {
            start_again(daemon, &run, &arm).await?;
            Ok(None)
        }
        None => start_new(daemon, &run, stage, role, diffs).await.map(Some),
    }
}

pub async fn start_beside_the_loop(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
    name: &str,
    stage: &str,
    this_stage: &str,
    diffs: &[changes::Diff],
    started: impl FnOnce(&ArmId, &str),
) -> Result<(), RpcError> {
    let cast = cast_with_every_file(daemon, run).await?;
    let no_arm = || RpcError::not_found("arm", name);
    let Part { arm, repo } = cast.arm_named(name).ok_or_else(no_arm)?;
    let mut stages = run.run.entries.iter().filter_map(|entry| match entry {
        LoopEntry::Stage(stage) => Some(stage),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => None,
    });
    let stage = stages
        .find(|own| own.name == stage)
        .ok_or_else(|| RpcError::not_found("stage", stage))?;
    let handoffs = run.handoffs_before(&stage.name);
    let prompt = ArmPrompt {
        task: &run.prompt,
        role: &arm.prompt,
        this_stage: Some(this_stage),
        handoffs: given(&handoffs),
        works_beside_the_loop: true,
        ..ArmPrompt::default()
    };
    let works_in = Some(repo.clone());
    let new = NewArm {
        session: run.session.clone(),
        repo: Some(repo.clone()),
        agent: agent_of(&arm, stage, run),
        worktree_of: None,
        joins: joined(run, &repo),
        models: levels(&arm, stage, run.model.clone(), &run.for_task),
        definition: Some(arm.clone()),
        rules: Some(prompt.rules().to_string()),
    };
    arm_methods::start_arm(daemon, new, |id| {
        let text = ArmPrompt {
            changes_files: names_for(daemon, diffs, id, works_in.as_ref()),
            ..prompt
        }
        .text();
        daemon.change_run(&run.session, |run| {
            run.beside.insert(id.clone(), arm.shown());
        });
        started(id, &text);
        text
    })
    .await?;
    Ok(())
}

pub async fn is_turned_off(daemon: &Arc<Daemon>, run: &TaskRun, name: &str) -> bool {
    let cast = cast_with_every_file(daemon, run).await;
    cast.is_ok_and(|cast| cast.arm_named(name).is_none())
}

async fn start_again(daemon: &Arc<Daemon>, run: &TaskRun, arm: &ArmId) -> Result<(), RpcError> {
    daemon.arms().until_saved(arm).await;
    let (_, record) = arm_record(daemon, arm)?;
    works(daemon, &run.session, arm);
    let params = json!({ "arm": arm });
    comeback_methods::start_again(Arc::clone(daemon), Some(params)).await?;
    if !record.queue.is_empty() {
        return Ok(());
    }
    let step = run.arm(arm).and_then(|arm| arm.step.as_ref());
    let step = step.and_then(|id| step_of(daemon, &run.session, id));
    let text = prompt::goes_on(step.as_ref().map(|step| step.text.as_str()));
    submit(daemon, &run.session, arm, text)
}

async fn start_new(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
    stage: &LoopStage,
    role: Role,
    diffs: &Diffs,
) -> Result<ArmId, RpcError> {
    let joins = role.works_in(run).and_then(|repo| joined(run, repo));
    let works_in = role.works_in(run).cloned();
    let Role {
        arm,
        repo,
        own_step,
    } = role;
    if run.place_in(&repo).is_none() {
        return Err(RpcError::not_found("repo", &repo.0));
    }
    let step = match &own_step {
        Some(step) => {
            set_step(daemon, run, &step.step, StepState::Running);
            Some(step.clone())
        }
        None if arm.may_edit() => take_step(daemon, run, &[], own_steps(stage, &repo)),
        None => None,
    };
    let handoffs = run.handoffs_before(&stage.name);
    let words = run.words_for(&stage.name);
    let shares_a_worktree = works_in
        .as_ref()
        .and_then(|repo| run.place_in(repo))
        .is_some_and(|place| place.worktree().is_some());
    let part_for_you = learning::part_for_you(daemon, run, &repo, arm.may_edit());
    if part_for_you.is_none() {
        learning::saves_that_no_part_was_left(daemon, run, &repo, arm.may_edit());
    }
    let prompt = ArmPrompt {
        task: &run.prompt,
        words_at_the_gate: words.as_deref(),
        role: &arm.prompt,
        this_stage: stage.prompt.as_deref(),
        learning_session: run.learns.as_ref().map(|own| {
            let code_goes = if shares_a_worktree {
                CodeGoes::InACopy
            } else {
                CodeGoes::InNewFiles
            };
            let job = match (
                learning_session::form_for(run, arm.may_edit()),
                part_for_you,
            ) {
                _ if learning_session::makes_the_map(run, &stage.name) => ForAnArm::MakesTheMap,
                _ if run.explores() && arm.writes_the_plan() => ForAnArm::PlansWhatIsNext,
                _ if run.finds_the_idea(&stage.name) => ForAnArm::FindsTheIdea,
                (Some(form), Some(size)) => ForAnArm::LeavesAPart {
                    form,
                    size,
                    code_goes,
                },
                _ => ForAnArm::Helps,
            };
            learning_session::for_an_arm(own, job)
        }),
        step: step.as_ref().map(|step| step.text.as_str()),
        handoffs: given(&handoffs),
        changes_files: Vec::new(),
        steps_changed: diffs.of_each_step(works_in.as_ref()),
        writes_the_plan: arm.writes_the_plan(),
        leaves_a_part: part_for_you.filter(|_| run.learns.is_none()),
        tells_the_story: arm.may_edit()
            && shares_a_worktree
            && stage.on_fail.is_none()
            && run.learns.is_none()
            && !run.for_a_bot,
        says_if_it_passed: stage.on_fail.is_some(),
        works_beside_the_loop: false,
        works_for_a_bot: run.for_a_bot,
    };
    let new = NewArm {
        session: run.session.clone(),
        repo: Some(repo.clone()),
        agent: agent_of(&arm, stage, run),
        worktree_of: None,
        joins,
        models: levels(&arm, stage, run.model.clone(), &run.for_task),
        definition: Some(arm.clone()),
        rules: Some(prompt::RULES.to_string()),
    };
    arm_methods::start_arm(daemon, new, |id| {
        let text = ArmPrompt {
            changes_files: names_for(daemon, &diffs.of_the_task, id, works_in.as_ref()),
            ..prompt
        }
        .text();
        daemon.change_run(&run.session, |run| {
            run.arms.push(RunArm {
                arm: id.clone(),
                name: arm.name.clone(),
                shown_name: arm.shown(),
                stage: stage.name.clone(),
                repo,
                own_step: own_step.map(|step| step.step),
                step: step.as_ref().map(|step| step.step.clone()),
                steps_done: Vec::new(),
                writes_the_plan: arm.writes_the_plan(),
                may_edit: arm.may_edit(),
                prompt: text.clone(),
                state: RunArmState::Working,
                result: None,
                handoff: None,
            });
        });
        text
    })
    .await
}

impl Role {
    fn waits(&self) -> Option<WaitingArm> {
        Some(WaitingArm {
            name: self.arm.name.clone(),
            step: self.own_step.as_ref()?.step.clone(),
        })
    }

    fn works_in(&self, run: &TaskRun) -> Option<&RepoId> {
        let place = run.place_in(&self.repo)?;
        let has_its_own = place.worktree().is_some() && !run.for_a_bot;
        let is_apart = self.own_step.is_some() && has_its_own;
        (!is_apart).then_some(&self.repo)
    }
}

fn joined(run: &TaskRun, repo: &RepoId) -> Option<Joined> {
    let others = run.places.iter().filter(|(own, _)| own != repo);
    Some(Joined {
        place: run.place_in(repo)?.clone(),
        other_folders: others
            .map(|(_, place)| match place.your_folder() {
                Some(folder) => OtherFolder::Plain(folder.to_path_buf()),
                None => OtherFolder::Repo(place.folder().to_path_buf()),
            })
            .collect(),
    })
}

pub fn levels(
    arm: &Arm,
    stage: &LoopStage,
    of_the_loop: Option<ModelSetting>,
    for_task: &ForThisTask,
) -> Levels {
    Levels::default()
        .with(ModelSource::Task, for_task.model_of(stage, &arm.name))
        .with(ModelSource::Arm, arm.model.clone())
        .with(ModelSource::LoopStage, stage.model.clone())
        .with(ModelSource::Loop, of_the_loop)
}

fn same_start(arm: &Arm, stage: &LoopStage, run: &TaskRun) -> SameStart {
    let nearest = levels(arm, stage, run.model.clone(), &run.for_task).resolve();
    let model = nearest.map(|model| model.setting);
    SameStart::of(arm, agent_of(arm, stage, run), model)
}

fn agent_of(arm: &Arm, stage: &LoopStage, run: &TaskRun) -> String {
    let nearest = levels(arm, stage, run.model.clone(), &run.for_task).resolve();
    nearest
        .and_then(|model| model.setting.agent)
        .unwrap_or_else(|| run.agent.clone())
}

async fn send_back(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    cast: &Cast,
    to: &LoopStage,
    why: &str,
) -> Result<(), CantStart> {
    let run = daemon.change_run(session, |run| {
        run.sends_back_to_steps(&to.name);
        run.clone()
    });
    let Some(run) = run else {
        return Ok(());
    };
    for arm in run.arms_of(&to.name).filter(|arm| arm.own_step.is_none()) {
        tell(daemon, session, &arm.arm, prompt::sent_back(why))
            .await
            .map_err(|error| CantStart {
                arm: arm.shown_name.clone(),
                error: Box::new(error),
            })?;
    }
    if run.waiting.is_empty() {
        return Ok(());
    }
    start_waiting(daemon, session, cast, to).await
}

async fn tell(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    arm: &ArmId,
    text: String,
) -> Result<(), RpcError> {
    comeback_methods::bring_back(daemon, arm).await;
    works(daemon, session, arm);
    submit(daemon, session, arm, text)
}

fn submit(daemon: &Daemon, session: &SessionId, arm: &ArmId, text: String) -> Result<(), RpcError> {
    let run = daemon.runs().get(session);
    let first = run.and_then(|run| Some(run.arm(arm)?.prompt.clone()));
    let in_full = prompt::for_a_new_agent_session(&first.unwrap_or_default(), &text);
    arms::submit_takos(daemon, arm, text, in_full)
}

fn works(daemon: &Daemon, session: &SessionId, arm: &ArmId) {
    daemon.change_run(session, |run| {
        if let Some(arm) = run.arm_mut(arm) {
            arm.state = RunArmState::Working;
            arm.result = None;
        }
    });
}

fn given(handoffs: &[(String, Handoff)]) -> Vec<Given<'_>> {
    let given = |(from, handoff)| Given { from, handoff };
    handoffs
        .iter()
        .map(|(from, handoff)| given((from.as_str(), handoff)))
        .collect()
}

fn own_steps<'a>(stage: &LoopStage, repo: &'a RepoId) -> Option<&'a RepoId> {
    (stage.runs == StageRuns::PerRepo).then_some(repo)
}

fn take_step(
    daemon: &Daemon,
    run: &TaskRun,
    done: &[StepId],
    only_in: Option<&RepoId>,
) -> Option<Step> {
    let plan = daemon.task(&run.session)?.plan?;
    let step = plan.steps.into_iter().find(|step| {
        let is_open = match step.state {
            StepState::Waiting => true,
            StepState::Running => step.repo.is_none() && only_in.is_some(),
            StepState::Done | StepState::Skipped => false,
        };
        let is_mine = step.repo.is_none() || only_in.is_none() || step.repo.as_ref() == only_in;
        is_open && is_mine && !done.contains(&step.step)
    })?;
    set_step(daemon, run, &step.step, StepState::Running);
    Some(step)
}

fn step_of(daemon: &Daemon, session: &SessionId, id: &StepId) -> Option<Step> {
    let plan = daemon.task(session)?.plan?;
    plan.steps.into_iter().find(|step| step.step == *id)
}

fn set_step(daemon: &Daemon, run: &TaskRun, step: &StepId, state: StepState) {
    if let Err(error) = tasks::set_step(daemon, &run.session, &run.task, step, state) {
        tracing::warn!(error = error.message, "can't change a plan step");
    }
}

fn end_step(daemon: &Daemon, session: &SessionId, arm: &ArmId) -> bool {
    let ended = daemon.change_run(session, |run| {
        let ended = run.arm_mut(arm)?;
        let step = ended.step.take()?;
        ended.steps_done.push(step.clone());
        let stage = ended.stage.clone();
        let every_arm_did_it = run
            .arms_of(&stage)
            .filter(|other| other.own_step.as_ref().is_none_or(|own| *own == step))
            .all(|other| other.steps_done.contains(&step));
        let is_apart = run.arm(arm)?.own_step.is_some();
        Some((run.clone(), step, every_arm_did_it, is_apart))
    });
    let Some((run, step, every_arm_did_it, is_apart)) = ended.flatten() else {
        return false;
    };
    let is_for_one_repo = step_of(daemon, session, &step).is_some_and(|step| step.repo.is_some());
    if every_arm_did_it || (is_for_one_repo && !is_apart) {
        set_step(daemon, &run, &step, StepState::Done);
    }
    true
}

async fn give_next_step(daemon: &Arc<Daemon>, session: &SessionId, arm: &ArmId) -> bool {
    let Some(run) = daemon.runs().get(session) else {
        return false;
    };
    let (Some(stage), Some(own)) = (run.run.stage(), run.arm(arm)) else {
        return false;
    };
    if own.own_step.is_some() {
        return false;
    }
    let Some(step) = take_step(daemon, &run, &own.steps_done, own_steps(stage, &own.repo)) else {
        return false;
    };
    daemon.change_run(session, |run| {
        if let Some(arm) = run.arm_mut(arm) {
            arm.step = Some(step.step.clone());
        }
    });
    let told = tell(daemon, session, arm, prompt::next_step(&step.text)).await;
    if told.is_err() {
        set_step(daemon, &run, &step.step, StepState::Waiting);
    }
    told.is_ok()
}

fn read_handoff(daemon: &Daemon, session: &SessionId, arm: &ArmId) -> Handoff {
    let history = daemon.arms().history(arm).unwrap_or_default();
    let message = last_message(&history);
    let handoff = Handoff::read(&message);
    if !handoff.is_too_long() {
        return handoff;
    }
    let run = daemon.runs().get(session);
    let place = run.and_then(|run| run.place_in(&run.arm(arm)?.repo).cloned());
    let worktree = place.as_ref().and_then(|place| place.worktree());
    let saved = match worktree {
        Some(worktree) => handoffs::save(&worktree.worktree, &arm.0, &message),
        None => handoffs::save_in_temp(&daemon.config().arm_temp.join(&arm.0), &message),
    };
    match saved {
        Ok(file) => handoff.cut_to_fit(file),
        Err(error) => {
            tracing::warn!(%error, arm = arm.0, "can't save a long handoff");
            handoff
        }
    }
}

pub fn last_message(history: &[Value]) -> String {
    let is_said = |update: &&Value| update["sessionUpdate"] == AGENT_MESSAGE;
    let mut newest_first: Vec<&str> = history
        .iter()
        .rev()
        .skip_while(|update| !is_said(update))
        .take_while(is_said)
        .filter_map(|update| update["content"]["text"].as_str())
        .collect();
    newest_first.reverse();
    newest_first.concat()
}
