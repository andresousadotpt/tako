use tako_protocol::RpcError;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    Plan, PlanChange, PlanChangedReason, PlanState, Step, StepChange, StepId, StepState, Task,
};

const STEP_PREFIX: &str = "s";

pub fn plan_of(task: &mut Task) -> Result<&mut Plan, RpcError> {
    task.plan
        .as_mut()
        .ok_or_else(|| RpcError::plan_changed(PlanChangedReason::State))
}

pub fn apply(plan: &mut Plan, change: PlanChange, repos: &[RepoId]) -> Result<(), RpcError> {
    if !may_change(plan.state, &change) {
        return Err(RpcError::plan_changed(PlanChangedReason::State));
    }
    let no_arm_wrote_a_step = plan.steps.is_empty();
    match change {
        PlanChange::Add { text, repo, after } => add(&mut plan.steps, &text, repo, after, repos),
        PlanChange::Edit { step, text, repo } => edit(&mut plan.steps, &step, &text, repo, repos),
        PlanChange::Move { step, after } => move_step(&mut plan.steps, &step, after),
        PlanChange::Skip { step } => set_state(&mut plan.steps, &step, StepState::Skipped),
        PlanChange::Restore { step } => set_state(&mut plan.steps, &step, StepState::Waiting),
        PlanChange::UseSteps => check_has_steps(&plan.steps),
        PlanChange::TryAgain
        | PlanChange::Loop { .. }
        | PlanChange::Intent { .. }
        | PlanChange::Known { .. }
        | PlanChange::Stakes { .. }
        | PlanChange::AddArm { .. }
        | PlanChange::LeaveOutArm { .. }
        | PlanChange::ArmModel { .. } => Err(RpcError::plan_changed(PlanChangedReason::State)),
    }?;
    if plan.state == PlanState::Stopped {
        plan.state = PlanState::Waiting;
    }
    if no_arm_wrote_a_step {
        plan.by = None;
    }
    plan.revision += 1;
    Ok(())
}

fn may_change(state: PlanState, change: &PlanChange) -> bool {
    match state {
        PlanState::Writing => false,
        PlanState::Stopped => matches!(change, PlanChange::UseSteps | PlanChange::Add { .. }),
        PlanState::Waiting | PlanState::Approved => *change != PlanChange::UseSteps,
    }
}

pub fn stop_writing(plan: &mut Plan) -> bool {
    if plan.state != PlanState::Writing {
        return false;
    }
    plan.state = PlanState::Stopped;
    plan.revision += 1;
    true
}

pub fn write_again(plan: &mut Plan) -> Result<(), RpcError> {
    if plan.state != PlanState::Stopped {
        return Err(RpcError::plan_changed(PlanChangedReason::State));
    }
    plan.state = PlanState::Writing;
    plan.revision += 1;
    Ok(())
}

pub fn approve(plan: &mut Plan, revision: u32) -> Result<(), RpcError> {
    if plan.state != PlanState::Waiting {
        return Err(RpcError::plan_changed(PlanChangedReason::State));
    }
    if plan.revision != revision {
        return Err(RpcError::plan_changed(PlanChangedReason::Revision));
    }
    let has_a_step_left = plan
        .steps
        .iter()
        .any(|step| matches!(step.state, StepState::Waiting | StepState::Running));
    if !plan.steps.is_empty() && !has_a_step_left {
        return Err(RpcError::no_step_left());
    }
    plan.state = PlanState::Approved;
    Ok(())
}

fn add(
    steps: &mut Vec<Step>,
    text: &str,
    repo: Option<RepoId>,
    after: Option<StepId>,
    repos: &[RepoId],
) -> Result<(), RpcError> {
    let text = checked_text(text)?;
    check_repo(repo.as_ref(), repos)?;
    let position = position_after(steps, after.as_ref())?;
    let new = Step {
        step: free_id(steps),
        text,
        repo,
        size: None,
        state: StepState::Waiting,
        changed: Some(StepChange::Added),
    };
    steps.insert(position, new);
    Ok(())
}

fn edit(
    steps: &mut [Step],
    step: &StepId,
    text: &str,
    repo: Option<RepoId>,
    repos: &[RepoId],
) -> Result<(), RpcError> {
    let position = position_to_change(steps, step)?;
    let text = checked_text(text)?;
    check_repo(repo.as_ref(), repos)?;
    let edited = &mut steps[position];
    edited.text = text;
    edited.repo = repo;
    edited.changed = Some(StepChange::Edited);
    Ok(())
}

fn move_step(steps: &mut Vec<Step>, step: &StepId, after: Option<StepId>) -> Result<(), RpcError> {
    if after.as_ref() == Some(step) {
        return Err(RpcError::step_after_itself());
    }
    let from = position_to_change(steps, step)?;
    let mut moved = steps[from].clone();
    let mut others = steps.clone();
    others.remove(from);
    let to = position_after(&others, after.as_ref())?;
    if to < from {
        moved.changed = Some(StepChange::MovedUp);
    } else if to > from {
        moved.changed = Some(StepChange::MovedDown);
    }
    others.insert(to, moved);
    *steps = others;
    Ok(())
}

fn set_state(steps: &mut [Step], step: &StepId, state: StepState) -> Result<(), RpcError> {
    let position = position_to_change(steps, step)?;
    steps[position].state = state;
    Ok(())
}

fn check_has_steps(steps: &[Step]) -> Result<(), RpcError> {
    if steps.is_empty() {
        return Err(RpcError::no_step_left());
    }
    Ok(())
}

fn checked_text(text: &str) -> Result<String, RpcError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(RpcError::step_needs_text());
    }
    Ok(text.to_string())
}

fn check_repo(repo: Option<&RepoId>, repos: &[RepoId]) -> Result<(), RpcError> {
    match repo {
        Some(repo) if !repos.contains(repo) => Err(RpcError::repo_not_in_session(repo)),
        _ => Ok(()),
    }
}

fn position_of(steps: &[Step], step: &StepId) -> Result<usize, RpcError> {
    steps
        .iter()
        .position(|listed| listed.step == *step)
        .ok_or_else(|| RpcError::not_found("step", &step.0))
}

fn position_to_change(steps: &[Step], step: &StepId) -> Result<usize, RpcError> {
    let position = position_of(steps, step)?;
    if steps[position].state.has_started() {
        return Err(RpcError::plan_changed(PlanChangedReason::StepStarted));
    }
    Ok(position)
}

fn position_after(steps: &[Step], after: Option<&StepId>) -> Result<usize, RpcError> {
    let position = match after {
        Some(after) => position_of(steps, after)? + 1,
        None => 0,
    };
    if steps[position..]
        .iter()
        .any(|step| step.state.has_started())
    {
        return Err(RpcError::plan_changed(PlanChangedReason::StepStarted));
    }
    Ok(position)
}

pub fn free_id(steps: &[Step]) -> StepId {
    let highest = steps
        .iter()
        .filter_map(|step| step.step.0.strip_prefix(STEP_PREFIX)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    StepId(format!("{STEP_PREFIX}{}", highest.saturating_add(1)))
}

#[cfg(test)]
mod tests {
    use tako_protocol::code;
    use tako_protocol::task::PlanChangedData;
    use tako_protocol::types::{InvalidParamsData, NotFoundData};
    use tako_testkit::sample_task;

    use super::*;

    const STATES: [StepState; 4] = [
        StepState::Waiting,
        StepState::Running,
        StepState::Done,
        StepState::Skipped,
    ];

    fn sample_plan() -> Plan {
        sample_task("plan-waiting").plan.unwrap()
    }

    fn plan_with(states: [StepState; 4]) -> Plan {
        let mut plan = sample_plan();
        for (step, state) in plan.steps.iter_mut().zip(states) {
            step.state = state;
            step.changed = None;
        }
        plan.state = PlanState::Approved;
        plan
    }

    fn id(step: &str) -> StepId {
        StepId(step.to_string())
    }

    fn api() -> RepoId {
        RepoId("github.com/example/api".to_string())
    }

    fn change(plan: &mut Plan, change: PlanChange) -> Result<(), RpcError> {
        apply(plan, change, &[api()])
    }

    fn add_after(after: Option<&str>) -> PlanChange {
        PlanChange::Add {
            text: " Accept the idempotency key in POST /sync ".to_string(),
            repo: Some(api()),
            after: after.map(id),
        }
    }

    fn edit_step(step: &str) -> PlanChange {
        PlanChange::Edit {
            step: id(step),
            text: "Show a banner".to_string(),
            repo: None,
        }
    }

    fn move_after(step: &str, after: Option<&str>) -> PlanChange {
        PlanChange::Move {
            step: id(step),
            after: after.map(id),
        }
    }

    fn order(plan: &Plan) -> Vec<&str> {
        plan.steps.iter().map(|step| step.step.0.as_str()).collect()
    }

    fn step<'a>(plan: &'a Plan, step: &str) -> &'a Step {
        plan.steps
            .iter()
            .find(|listed| listed.step == id(step))
            .unwrap()
    }

    fn reason(error: &RpcError) -> PlanChangedReason {
        assert_eq!(error.code, code::PLAN_CHANGED);
        error.data_as::<PlanChangedData>().unwrap().reason
    }

    fn refused_field(error: &RpcError) -> String {
        assert_eq!(error.code, code::INVALID_PARAMS);
        error.data_as::<InvalidParamsData>().unwrap().field
    }

    fn missing(error: &RpcError) -> (String, String) {
        let data: NotFoundData = error.data_as().unwrap();
        (data.kind, data.id)
    }

    #[test]
    fn the_sample_has_the_steps_these_tests_use() {
        assert_eq!(order(&sample_plan()), ["s1", "s3", "s2", "s4"]);
    }

    #[test]
    fn adds_a_step_after_another_or_first() {
        let mut plan = sample_plan();
        change(&mut plan, add_after(Some("s2"))).unwrap();
        change(&mut plan, add_after(None)).unwrap();
        assert_eq!(order(&plan), ["s6", "s1", "s3", "s2", "s5", "s4"]);
        assert_eq!(
            *step(&plan, "s5"),
            Step {
                step: id("s5"),
                text: "Accept the idempotency key in POST /sync".to_string(),
                repo: Some(api()),
                size: None,
                state: StepState::Waiting,
                changed: Some(StepChange::Added),
            }
        );
    }

    #[test]
    fn edits_the_text_and_the_repo() {
        let mut plan = sample_plan();
        change(&mut plan, edit_step("s1")).unwrap();
        let edited = step(&plan, "s1");
        assert_eq!(edited.text, "Show a banner");
        assert_eq!(edited.repo, None);
        assert_eq!(edited.changed, Some(StepChange::Edited));
    }

    #[test]
    fn moves_a_step_up_down_and_first() {
        let mut plan = sample_plan();
        change(&mut plan, move_after("s4", Some("s1"))).unwrap();
        assert_eq!(order(&plan), ["s1", "s4", "s3", "s2"]);
        assert_eq!(step(&plan, "s4").changed, Some(StepChange::MovedUp));
        change(&mut plan, move_after("s1", Some("s2"))).unwrap();
        assert_eq!(order(&plan), ["s4", "s3", "s2", "s1"]);
        assert_eq!(step(&plan, "s1").changed, Some(StepChange::MovedDown));
        change(&mut plan, move_after("s2", None)).unwrap();
        assert_eq!(order(&plan), ["s2", "s4", "s3", "s1"]);
    }

    #[test]
    fn a_step_dropped_where_it_was_keeps_its_last_change() {
        let mut plan = sample_plan();
        change(&mut plan, move_after("s1", None)).unwrap();
        assert_eq!(order(&plan), ["s1", "s3", "s2", "s4"]);
        assert_eq!(step(&plan, "s1").changed, None);
    }

    #[test]
    fn a_skipped_step_stays_in_its_place_and_comes_back() {
        let mut plan = sample_plan();
        change(&mut plan, PlanChange::Skip { step: id("s3") }).unwrap();
        assert_eq!(step(&plan, "s3").state, StepState::Skipped);
        assert_eq!(order(&plan), ["s1", "s3", "s2", "s4"]);
        change(&mut plan, PlanChange::Restore { step: id("s3") }).unwrap();
        assert_eq!(step(&plan, "s3").state, StepState::Waiting);
        assert_eq!(step(&plan, "s3").changed, Some(StepChange::MovedUp));
    }

    #[test]
    fn a_step_changes_only_until_it_starts() {
        let changes = [
            edit_step("s4"),
            move_after("s4", Some("s2")),
            PlanChange::Skip { step: id("s4") },
            PlanChange::Restore { step: id("s4") },
        ];
        for state in STATES {
            for asked in &changes {
                let before = plan_with([StepState::Done, StepState::Done, StepState::Done, state]);
                let mut plan = before.clone();
                let changed = change(&mut plan, asked.clone());
                if state.has_started() {
                    assert_eq!(
                        reason(&changed.unwrap_err()),
                        PlanChangedReason::StepStarted
                    );
                    assert_eq!(plan, before, "{asked:?} on a {state:?} step");
                } else {
                    assert!(changed.is_ok(), "{asked:?} on a {state:?} step");
                }
            }
        }
    }

    #[test]
    fn no_step_goes_above_one_that_started() {
        let before = plan_with([
            StepState::Done,
            StepState::Running,
            StepState::Waiting,
            StepState::Waiting,
        ]);
        for asked in [
            move_after("s4", Some("s1")),
            move_after("s4", None),
            add_after(Some("s1")),
            add_after(None),
        ] {
            let mut plan = before.clone();
            let error = change(&mut plan, asked).unwrap_err();
            assert_eq!(reason(&error), PlanChangedReason::StepStarted);
            assert_eq!(plan, before);
        }
        let mut plan = before;
        change(&mut plan, move_after("s4", Some("s3"))).unwrap();
        change(&mut plan, add_after(Some("s3"))).unwrap();
        assert_eq!(order(&plan), ["s1", "s3", "s5", "s4", "s2"]);
    }

    #[test]
    fn a_skipped_step_comes_back_above_one_that_started() {
        let mut plan = plan_with([
            StepState::Skipped,
            StepState::Running,
            StepState::Waiting,
            StepState::Waiting,
        ]);
        change(&mut plan, PlanChange::Restore { step: id("s1") }).unwrap();
        assert_eq!(step(&plan, "s1").state, StepState::Waiting);
        assert_eq!(order(&plan)[0], "s1");
    }

    #[test]
    fn refuses_bad_fields_and_names_them() {
        let empty = PlanChange::Edit {
            step: id("s1"),
            text: "  ".to_string(),
            repo: None,
        };
        let other_repo = PlanChange::Add {
            text: "Tidy up".to_string(),
            repo: Some(RepoId("github.com/example/docs".to_string())),
            after: None,
        };
        for (asked, field) in [
            (empty, "text"),
            (other_repo, "repo"),
            (move_after("s1", Some("s1")), "after"),
        ] {
            let mut plan = sample_plan();
            let error = change(&mut plan, asked).unwrap_err();
            assert_eq!(refused_field(&error), field);
            assert_eq!(plan, sample_plan());
        }
    }

    #[test]
    fn a_step_nobody_knows_is_not_found() {
        for asked in [edit_step("s9"), add_after(Some("s9"))] {
            let error = change(&mut sample_plan(), asked).unwrap_err();
            assert_eq!(missing(&error), ("step".to_string(), "s9".to_string()));
        }
    }

    #[test]
    fn the_revision_goes_up_once_per_change() {
        let mut plan = sample_plan();
        let first = plan.revision;
        for (count, asked) in [
            add_after(None),
            edit_step("s1"),
            move_after("s1", None),
            PlanChange::Skip { step: id("s1") },
            PlanChange::Restore { step: id("s1") },
        ]
        .into_iter()
        .enumerate()
        {
            change(&mut plan, asked).unwrap();
            assert_eq!(plan.revision as usize, first as usize + count + 1);
        }
        change(&mut plan, edit_step("s9")).unwrap_err();
        assert_eq!(plan.revision, first + 5);
    }

    #[test]
    fn a_plan_an_arm_still_writes_takes_no_change() {
        let mut plan = sample_plan();
        plan.state = PlanState::Writing;
        for asked in [edit_step("s1"), add_after(None), PlanChange::UseSteps] {
            let error = change(&mut plan, asked).unwrap_err();
            assert_eq!(reason(&error), PlanChangedReason::State);
        }
    }

    fn stopped_plan() -> Plan {
        let mut plan = sample_plan();
        plan.state = PlanState::Writing;
        assert!(stop_writing(&mut plan));
        plan
    }

    #[test]
    fn only_a_plan_that_is_being_written_can_stop() {
        let mut plan = sample_plan();
        let first = plan.revision;
        assert!(!stop_writing(&mut plan));
        assert_eq!(plan, sample_plan());
        let stopped = stopped_plan();
        assert_eq!(
            (stopped.state, stopped.revision),
            (PlanState::Stopped, first + 1)
        );
    }

    #[test]
    fn a_stopped_plan_waits_for_you_with_the_steps_it_has() {
        let mut plan = stopped_plan();
        let (steps, revision) = (plan.steps.clone(), plan.revision);
        change(&mut plan, PlanChange::UseSteps).unwrap();
        assert_eq!(plan.state, PlanState::Waiting);
        assert_eq!(plan.steps, steps);
        assert_eq!(plan.revision, revision + 1);
        let twice = change(&mut plan, PlanChange::UseSteps).unwrap_err();
        assert_eq!(reason(&twice), PlanChangedReason::State);
    }

    #[test]
    fn a_stopped_plan_with_no_step_waits_with_your_first_one() {
        let mut plan = stopped_plan();
        plan.steps.clear();
        let error = change(&mut plan, PlanChange::UseSteps).unwrap_err();
        assert_eq!(refused_field(&error), "steps");
        assert_eq!(plan.state, PlanState::Stopped);
        change(&mut plan, add_after(None)).unwrap();
        assert_eq!(plan.state, PlanState::Waiting);
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.by, None);
    }

    #[test]
    fn a_stopped_plan_takes_no_other_change_and_no_go() {
        let mut plan = stopped_plan();
        let edit = change(&mut plan, edit_step("s1")).unwrap_err();
        assert_eq!(reason(&edit), PlanChangedReason::State);
        let revision = plan.revision;
        let go = approve(&mut plan, revision).unwrap_err();
        assert_eq!(reason(&go), PlanChangedReason::State);
    }

    #[test]
    fn go_approves_only_the_plan_you_saw() {
        let mut plan = sample_plan();
        let seen = plan.revision;
        change(&mut plan, edit_step("s1")).unwrap();
        let old = approve(&mut plan, seen).unwrap_err();
        assert_eq!(reason(&old), PlanChangedReason::Revision);
        approve(&mut plan, seen + 1).unwrap();
        assert_eq!(plan.state, PlanState::Approved);
        assert_eq!(plan.revision, seen + 1);
        let twice = approve(&mut plan, seen + 1).unwrap_err();
        assert_eq!(reason(&twice), PlanChangedReason::State);
    }

    #[test]
    fn go_needs_a_step_to_run_unless_the_loop_has_no_steps() {
        let mut plan = sample_plan();
        let revision = plan.revision;
        for step in &mut plan.steps {
            step.state = StepState::Skipped;
        }
        let error = approve(&mut plan, revision).unwrap_err();
        assert_eq!(refused_field(&error), "steps");
        plan.steps.clear();
        approve(&mut plan, revision).unwrap();
    }
}
