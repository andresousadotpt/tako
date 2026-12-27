use std::fs;

use tako_integration::arms::rpc_error;
use tako_integration::loops::{Actor, LoopTest, TASK, turn, two_steps};
use tako_protocol::RpcError;
use tako_protocol::arm_file::{ArmOffPlace, ArmSetOffParams};
use tako_protocol::code;
use tako_protocol::session::ArmState;
use tako_protocol::task::{
    ArmOff, LoopCantStartData, LoopSource, PlanArm, PlanChange, PlanChangedReason, PlanState, Task,
    WhyNoLoop,
};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nstages:\n    - stage: plan\n      arms: [planner]\n    - gate: plan\n    - stage: write\n      arms: [maker]\n    - stage: review\n      arms: [judge]\n";
const QUICK: &str = "name: quick\nstages:\n    - stage: write\n      arms: [maker]\n";
const BROKEN: &str = "name: broken\nstages:\n    - stage: write\n      arms: [makr]\n";

fn waits_for_go() -> LoopTest {
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    let (planned, made, judged) = (two_steps(), turn("", "Made it."), turn("", "It's fine."));
    let actors = [
        actor("planner", "tools: [read]\noutput: plan", &planned),
        actor("maker", "tools: [read, edit]", &made),
        actor("judge", "tools: [read]", &judged),
    ];
    let test = LoopTest::start(FAKE_AGENT, SHIP, &actors);
    for (name, text) in [("quick", QUICK), ("broken", BROKEN)] {
        fs::write(test.home.path().join(format!("loops/{name}.yaml")), text).unwrap();
    }
    test.until_task(|task| state_of(task) == Some(PlanState::Waiting));
    test
}

fn state_of(task: &Task) -> Option<PlanState> {
    task.plan.as_ref().map(|plan| plan.state)
}

fn pick(test: &LoopTest, name: &str) -> Result<(), RpcError> {
    let change = PlanChange::Loop {
        name: name.to_string(),
    };
    let task = test.task().task;
    let changed = test
        .arms
        .app
        .change_plan(&test.arms.session, &task, &change);
    changed
        .map(|_| ())
        .map_err(|error| rpc_error(Err::<(), _>(error)))
}

fn turn_off(test: &LoopTest, name: &str, is_off: bool, place: ArmOffPlace) {
    let params = ArmSetOffParams {
        name: name.to_string(),
        is_off,
        place,
    };
    test.arms.app.set_arm_off(&params).unwrap();
}

fn in_the_session(test: &LoopTest) -> ArmOffPlace {
    ArmOffPlace::Session {
        session: test.arms.session.clone(),
    }
}

fn arm(test: &LoopTest, name: &str) -> PlanArm {
    let arms = test.task().plan.unwrap().arms;
    arms.into_iter().find(|arm| arm.arm_file == name).unwrap()
}

#[test]
fn another_loop_takes_the_place_of_the_one_that_waits_for_go() {
    let test = waits_for_go();
    let planner = test.arm_of("planner");
    let worktrees = |test: &LoopTest| {
        let folder = test.repo.path().join(".git/worktrees");
        fs::read_dir(folder).unwrap().count()
    };
    let before = worktrees(&test);

    pick(&test, "quick").unwrap();
    test.until_run_has("is: done");

    let plan = test.task().plan.unwrap();
    assert_eq!(plan.loop_choice.runs, "quick");
    let task_level = &plan.loop_choice.levels[0];
    assert_eq!(task_level.from, LoopSource::Task);
    assert_eq!(task_level.name.as_deref(), Some("quick"));
    assert!(plan.steps.is_empty());
    assert_eq!(test.prompts("maker").len(), 1);
    assert!(test.prompts("maker")[0].contains(TASK));
    assert!(test.prompts("judge").is_empty());
    assert_eq!(worktrees(&test), before);
    let arms = test.arms.app.get_session(&test.arms.session).unwrap().arms;
    let planner = arms.iter().find(|arm| arm.arm == planner).unwrap();
    assert_eq!(planner.state, ArmState::Stopped);
}

#[test]
fn a_loop_that_cant_start_leaves_the_one_you_have() {
    let test = waits_for_go();
    let before = test.task();

    let refused = pick(&test, "broken").unwrap_err();
    assert_eq!(refused.code, code::LOOP_CANT_START);
    let data: LoopCantStartData = refused.data_as().unwrap();
    assert_eq!(data.loop_choice.runs, "broken");
    let WhyNoLoop::BrokenFile { error } = data.why else {
        panic!("the file has an error");
    };
    assert_eq!(error.message, "No arm is named makr.");
    assert_eq!(error.line, Some(4));

    let unknown = pick(&test, "nope").unwrap_err();
    assert_eq!(unknown.message, "No loop is named nope.");
    assert_eq!(test.task(), before);
}

#[test]
fn a_loop_cant_change_after_go() {
    let test = waits_for_go();
    test.press_go();
    let refused = pick(&test, "quick").unwrap_err();
    let state = RpcError::plan_changed(PlanChangedReason::State);
    assert_eq!(refused, state);
}

#[test]
fn an_arm_you_turn_off_stays_in_the_plan_and_says_where() {
    let test = waits_for_go();
    assert_eq!(arm(&test, "judge").off, None);

    turn_off(&test, "judge", true, ArmOffPlace::You);
    assert_eq!(arm(&test, "judge").off, Some(ArmOff::You));
    turn_off(&test, "judge", true, in_the_session(&test));
    assert_eq!(arm(&test, "judge").off, Some(ArmOff::Session));
    let shown: Vec<String> = stages(&test);
    assert_eq!(shown, ["Plan", "You", "Write"]);

    turn_off(&test, "judge", false, ArmOffPlace::You);
    turn_off(&test, "judge", false, in_the_session(&test));
    assert_eq!(arm(&test, "judge").off, None);
    assert_eq!(stages(&test), ["Plan", "You", "Write", "Review"]);
}

fn stages(test: &LoopTest) -> Vec<String> {
    let run = test.task().run.unwrap();
    run.stages.into_iter().map(|stage| stage.name).collect()
}

#[test]
fn go_needs_an_arm_that_is_on() {
    let test = waits_for_go();
    for name in ["maker", "judge"] {
        turn_off(&test, name, true, in_the_session(&test));
    }
    let task = test.task();
    let revision = task.plan.as_ref().unwrap().revision;
    let app = &test.arms.app;
    let refused = rpc_error(app.start_task(&test.arms.session, &task.task, revision));
    assert_eq!(refused.message, "Every arm in this loop is off.");
    assert_eq!(state_of(&test.task()), Some(PlanState::Waiting));

    turn_off(&test, "judge", false, in_the_session(&test));
    test.press_go();
    test.until_run_has("is: done");
    assert!(test.prompts("maker").is_empty());
    assert_eq!(test.prompts("judge").len(), 1);
}
