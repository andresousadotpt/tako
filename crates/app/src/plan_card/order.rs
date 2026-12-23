use tako_protocol::task::{Plan, PlanState, Step, StepId, StepState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub step: StepId,
    pub after: Option<StepId>,
}

pub fn dropped_on(steps: &[Step], step: &StepId, target: &StepId) -> Option<Move> {
    move_to(steps, step, position_of(steps, target)?)
}

pub fn one_place(steps: &[Step], step: &StepId, direction: Direction) -> Option<Move> {
    let from = position_of(steps, step)?;
    let to = match direction {
        Direction::Up => from.checked_sub(1)?,
        Direction::Down => from + 1,
    };
    dropped_on(steps, step, &steps.get(to)?.step)
}

fn move_to(steps: &[Step], step: &StepId, to: usize) -> Option<Move> {
    let from = position_of(steps, step)?;
    if from == to || steps[from].state.has_started() {
        return None;
    }
    let others = without(steps, from);
    has_no_started_step(&others[to..]).then(|| Move {
        step: step.clone(),
        after: to.checked_sub(1).map(|before| others[before].step.clone()),
    })
}

pub fn moved(steps: &[Step], change: &Move) -> Vec<Step> {
    let Some(from) = position_of(steps, &change.step) else {
        return steps.to_vec();
    };
    let mut others = without(steps, from);
    let to = match &change.after {
        Some(after) => position_of(&others, after).map_or(others.len(), |place| place + 1),
        None => 0,
    };
    others.insert(to, steps[from].clone());
    others
}

pub fn place_for_a_new_step(steps: &[Step], focused: Option<&StepId>) -> Option<StepId> {
    focused
        .and_then(|step| position_of(steps, step))
        .filter(|place| has_no_started_step(&steps[place + 1..]))
        .map(|place| &steps[place])
        .or(steps.last())
        .map(|step| step.step.clone())
}

pub fn can_go(plan: &Plan) -> bool {
    let is_left = |step: &Step| matches!(step.state, StepState::Waiting | StepState::Running);
    plan.state == PlanState::Waiting && (plan.steps.is_empty() || plan.steps.iter().any(is_left))
}

pub fn every_step_is_skipped(steps: &[Step]) -> bool {
    !steps.is_empty() && steps.iter().all(|step| step.state == StepState::Skipped)
}

pub fn position_of(steps: &[Step], step: &StepId) -> Option<usize> {
    steps.iter().position(|listed| listed.step == *step)
}

fn without(steps: &[Step], place: usize) -> Vec<Step> {
    let mut others = steps.to_vec();
    others.remove(place);
    others
}

fn has_no_started_step(steps: &[Step]) -> bool {
    !steps.iter().any(|step| step.state.has_started())
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample_task;

    use super::*;

    fn waiting_plan() -> Plan {
        sample_task("plan-waiting").plan.unwrap()
    }

    fn running_steps() -> Vec<Step> {
        sample_task("plan-running").plan.unwrap().steps
    }

    fn id(step: &str) -> StepId {
        StepId(step.to_string())
    }

    fn change(step: &str, after: Option<&str>) -> Option<Move> {
        Some(Move {
            step: id(step),
            after: after.map(id),
        })
    }

    fn names(steps: &[Step]) -> Vec<&str> {
        steps.iter().map(|step| step.step.0.as_str()).collect()
    }

    #[test]
    fn a_dropped_step_takes_the_place_of_the_one_under_it() {
        let steps = waiting_plan().steps;
        assert_eq!(names(&steps), ["s1", "s3", "s2", "s4"]);
        assert_eq!(
            dropped_on(&steps, &id("s4"), &id("s3")),
            change("s4", Some("s1"))
        );
        assert_eq!(
            dropped_on(&steps, &id("s1"), &id("s2")),
            change("s1", Some("s2"))
        );
        assert_eq!(dropped_on(&steps, &id("s2"), &id("s1")), change("s2", None));
    }

    #[test]
    fn a_step_dropped_where_it_was_doesnt_move() {
        let steps = waiting_plan().steps;
        assert_eq!(dropped_on(&steps, &id("s3"), &id("s3")), None);
    }

    #[test]
    fn a_key_moves_a_step_one_place_and_stops_at_the_ends() {
        let steps = waiting_plan().steps;
        let up = |step| one_place(&steps, &id(step), Direction::Up);
        let down = |step| one_place(&steps, &id(step), Direction::Down);
        assert_eq!(up("s2"), change("s2", Some("s1")));
        assert_eq!(down("s3"), change("s3", Some("s2")));
        assert_eq!(up("s1"), None);
        assert_eq!(down("s4"), None);
    }

    #[test]
    fn no_step_moves_above_one_that_has_started() {
        let steps = running_steps();
        assert_eq!(dropped_on(&steps, &id("s4"), &id("s3")), None);
        assert_eq!(dropped_on(&steps, &id("s3"), &id("s4")), None);
    }

    #[test]
    fn the_moved_steps_have_the_order_takod_will_send() {
        let steps = waiting_plan().steps;
        for (step, target) in [("s4", "s1"), ("s1", "s4"), ("s3", "s2")] {
            let change = dropped_on(&steps, &id(step), &id(target)).unwrap();
            let shown = moved(&steps, &change);
            let place = position_of(&steps, &id(target)).unwrap();
            assert_eq!(shown[place].step, id(step));
            assert_eq!(shown.len(), steps.len());
        }
    }

    #[test]
    fn a_new_step_goes_after_the_step_with_the_focus_or_last() {
        let steps = waiting_plan().steps;
        let after = |focused: Option<&str>| place_for_a_new_step(&steps, focused.map(id).as_ref());
        assert_eq!(after(Some("s3")), Some(id("s3")));
        assert_eq!(after(None), Some(id("s4")));
        assert_eq!(after(Some("gone")), Some(id("s4")));
        assert_eq!(place_for_a_new_step(&[], None), None);
    }

    #[test]
    fn a_new_step_goes_after_every_step_that_has_started() {
        let steps = running_steps();
        assert_eq!(
            place_for_a_new_step(&steps, Some(&id("s1"))),
            Some(id("s4"))
        );
    }

    #[test]
    fn go_needs_a_plan_that_waits_and_a_step_to_run() {
        let mut plan = waiting_plan();
        assert!(can_go(&plan));
        for step in &mut plan.steps {
            step.state = StepState::Skipped;
        }
        assert!(!can_go(&plan));
        plan.steps.clear();
        assert!(can_go(&plan));
        plan.state = PlanState::Approved;
        assert!(!can_go(&plan));
    }
}
