use tako_protocol::blank::Blank;
use tako_protocol::retro::Retro;
use tako_protocol::session::{ArmState, SessionArm, SessionInfo};
use tako_protocol::task::{
    Compare, LoopRun, LoopRunState, PlanState, RunStage, RunStageArm, RunStageArmState,
    RunStageState, Task,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtWork {
    Arms(usize),
    BetweenStages,
}

pub fn who_works(info: &SessionInfo) -> Option<AtWork> {
    let run = info.task.as_ref().and_then(|task| task.run.as_ref());
    if run.is_some_and(waits_at_a_gate) {
        return None;
    }
    let counts = |arm: &&SessionArm| run.is_none_or(|run| is_in_a_stage(run, arm));
    let working = info.arms.iter().filter(|arm| works(arm)).filter(counts);
    match working.count() {
        0 if run.is_some_and(goes_to_the_next_stage) => Some(AtWork::BetweenStages),
        0 => None,
        arms => Some(AtWork::Arms(arms)),
    }
}

fn works(arm: &SessionArm) -> bool {
    let waits =
        arm.paused.is_some() || arm.waits_for.is_some() || arm.waits_for_fetch || arm.prompt_waits;
    arm.in_turn && arm.state == ArmState::Running && !waits
}

fn waits_at_a_gate(run: &LoopRun) -> bool {
    matches!(
        run.state,
        LoopRunState::WaitsForGo
            | LoopRunState::WaitsForYou { .. }
            | LoopRunState::WaitsForYourPart
    )
}

fn is_in_a_stage(run: &LoopRun, arm: &SessionArm) -> bool {
    let mut arms = run.stages.iter().flat_map(|stage| &stage.arms);
    arms.any(|own| own.arm == arm.arm)
}

fn goes_to_the_next_stage(run: &LoopRun) -> bool {
    let is_now = |stage: &&RunStage| stage.state == RunStageState::Now;
    let works = |arm: &RunStageArm| arm.state == RunStageArmState::Working;
    let mut arms_now = run
        .stages
        .iter()
        .filter(is_now)
        .flat_map(|stage| &stage.arms);
    run.state == LoopRunState::Running && !arms_now.any(works)
}

pub fn asks_you(info: &SessionInfo) -> bool {
    let has_failed = |arm: &SessionArm| arm.failure.is_some() || arm.state == ArmState::Failed;
    info.first_message.is_some()
        || info.arms.iter().any(has_failed)
        || info.task.as_ref().is_some_and(asks_you_in)
}

fn asks_you_in(task: &Task) -> bool {
    let plan = task.plan.as_ref().map(|plan| plan.state);
    matches!(plan, Some(PlanState::Waiting | PlanState::Stopped))
        || task.run.as_ref().is_some_and(LoopRun::waits_for_you)
        || task.guess_to_wait_for().is_some()
        || task.explain_to_wait_for().is_some()
        || task.blank.as_ref().is_some_and(Blank::is_open)
        || task.retro == Some(Retro::Open)
}

pub fn has_an_open_compare(info: &SessionInfo) -> bool {
    let task = info.task.as_ref();
    task.is_some_and(|task| task.compares.iter().any(Compare::is_open))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tako_testkit::{LoopMoment, sample_loop};

    use super::*;

    fn arm(name: &str) -> Value {
        json!({
            "arm": name, "agent": "claude-code", "repo": "github.com/acme/api", "worktree": null,
            "branch": null, "state": "running", "mode": null, "model": null, "paused": null,
            "in_turn": true,
        })
    }

    fn with(mut arm: Value, field: &str, value: Value) -> Value {
        arm[field] = value;
        arm
    }

    fn session(task: Option<Task>, arms: Vec<Value>) -> SessionInfo {
        let info = json!({
            "session": "api", "folders": [], "repos": [], "mode": "ask", "model": null,
            "arms": arms, "first_message": null, "task": task,
        });
        serde_json::from_value(info).unwrap()
    }

    fn running() -> Task {
        sample_loop(LoopMoment::Running)
    }

    fn arm_of_the_stage_now(task: &Task) -> String {
        let run = task.run.as_ref().unwrap();
        let mut stages = run.stages.iter();
        let now = stages.find(|stage| stage.state == RunStageState::Now);
        now.unwrap().arms[0].arm.0.clone()
    }

    #[test]
    fn with_no_loop_any_arm_in_a_turn_works() {
        let two = vec![arm("a-1"), arm("b-1")];
        assert_eq!(who_works(&session(None, two)), Some(AtWork::Arms(2)));
        let idle = with(arm("a-1"), "in_turn", json!(false));
        assert_eq!(who_works(&session(None, vec![idle])), None);
    }

    #[test]
    fn an_arm_that_waits_or_is_in_its_cli_doesnt_work() {
        let pause = json!({"agent": "claude-code", "until": null});
        for (field, value) in [
            ("paused", pause),
            ("waits_for", json!("b-1")),
            ("waits_for_fetch", json!(true)),
            ("prompt_waits", json!(true)),
            ("state", json!("attached")),
        ] {
            let waits = with(arm("a-1"), field, value);
            assert_eq!(who_works(&session(None, vec![waits])), None, "{field}");
        }
    }

    #[test]
    fn in_a_loop_only_the_arms_of_its_stages_count() {
        let task = running();
        let writer = arm(&arm_of_the_stage_now(&task));
        let both = vec![writer.clone(), arm("scribe-1")];
        let both = session(Some(task.clone()), both);
        assert_eq!(who_works(&both), Some(AtWork::Arms(1)));
        let idle = with(writer, "in_turn", json!(false));
        let scribe = session(Some(task), vec![idle, arm("scribe-1")]);
        assert_eq!(who_works(&scribe), None);
    }

    #[test]
    fn a_loop_works_while_it_goes_to_the_next_stage() {
        let mut task = running();
        let run = task.run.as_mut().unwrap();
        for arm in run.stages.iter_mut().flat_map(|stage| &mut stage.arms) {
            arm.state = RunStageArmState::Done;
        }
        let between = session(Some(task.clone()), Vec::new());
        assert_eq!(who_works(&between), Some(AtWork::BetweenStages));
        task.run.as_mut().unwrap().state = LoopRunState::Done;
        assert_eq!(who_works(&session(Some(task), Vec::new())), None);
    }

    #[test]
    fn a_loop_that_is_over_works_when_you_send_a_prompt() {
        let mut task = running();
        let writer = arm(&arm_of_the_stage_now(&task));
        task.run.as_mut().unwrap().state = LoopRunState::Done;
        let info = session(Some(task), vec![writer]);
        assert_eq!(who_works(&info), Some(AtWork::Arms(1)));
    }

    #[test]
    fn a_loop_that_waits_for_you_asks_and_doesnt_work() {
        let task = sample_loop(LoopMoment::AtAGate);
        let info = session(Some(task), vec![arm("reader-1")]);
        assert_eq!(who_works(&info), None);
        assert!(asks_you(&info));
        assert!(!asks_you(&session(Some(running()), Vec::new())));
    }

    #[test]
    fn a_failed_arm_and_a_retro_ask_you_something() {
        let failed = with(arm("a-1"), "state", json!("failed"));
        assert!(asks_you(&session(None, vec![failed])));
        let mut task = running();
        task.retro = Some(Retro::Open);
        assert!(asks_you(&session(Some(task), Vec::new())));
    }
}
