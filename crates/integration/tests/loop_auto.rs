use std::fs;

use tako_integration::arms::rpc_error;
use tako_integration::loops::{Actor, LoopTest, turn, two_steps, verdict};
use tako_protocol::RpcError;
use tako_protocol::model::{ModelSetting, ModelSource};
use tako_protocol::task::{
    ArmOff, Intent, LoopSource, PlanArm, PlanChange, PlanChangedReason, PlanState, Stakes, Task,
};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str = "name: ship\nintent: feature\nstages:\n    - stage: read\n      arms: [reader]\n    - stage: plan\n      arms: [splitter]\n    - gate: plan\n    - stage: write\n      arms: [writer]\n    - stage: test\n      arms: [tester]\n    - stage: review\n      arms: [reviewer, skeptic]\n      on_fail: { back_to: write, max: 1 }\n";
const LOOK: &str =
    "name: look\nintent: research\nstages:\n    - stage: read\n      arms: [reader]\n";
const TYPO: &str = "Fix a typo in README.md";

fn auto(prompt: &str, written: &str) -> LoopTest {
    let read = turn("", "I read it.");
    let planned = two_steps();
    let change = format!("    - write: {{ path: {written}, text: new }}\n");
    let wrote = turn(&change, "Wrote it.") + &turn("", "And the next step.");
    let tested = turn("", "It works.");
    let passed = verdict(true, "It's fine.");
    let actor = |name, fields, turns| Actor {
        name,
        fields,
        turns,
    };
    let actors = [
        actor("reader", "tools: [read]", &read),
        actor("splitter", "tools: [read]\noutput: plan", &planned),
        actor("writer", "tools: [read, edit]", &wrote),
        actor("tester", "tools: [read]", &tested),
        actor("reviewer", "tools: [read]", &passed),
        actor("skeptic", "tools: [read]", &passed),
    ];
    let test = LoopTest::prepare(FAKE_AGENT, SHIP, &actors);
    fs::write(test.home.path().join("loops/look.yaml"), LOOK).unwrap();
    test.arms.start("reader", prompt);
    test
}

fn waits_for_go(task: &Task) -> bool {
    let state = task.plan.as_ref().map(|plan| plan.state);
    state == Some(PlanState::Waiting)
}

fn change(test: &LoopTest, change: PlanChange) -> Result<(), RpcError> {
    let task = test.task().task;
    let session = &test.arms.session;
    let changed = test.arms.app.change_plan(session, &task, &change);
    changed
        .map(|_| ())
        .map_err(|error| rpc_error(Err::<(), _>(error)))
}

fn row(test: &LoopTest, name: &str) -> PlanArm {
    let arms = test.task().plan.unwrap().arms;
    arms.into_iter().find(|arm| arm.arm_file == name).unwrap()
}

fn not_needed(test: &LoopTest) -> Vec<String> {
    let arms = test.task().plan.unwrap().arms.into_iter();
    arms.filter(|arm| arm.off == Some(ArmOff::NotNeeded))
        .map(|arm| arm.arm_file)
        .collect()
}

fn spot(stage: &str, arm: &str) -> (String, String) {
    (stage.to_string(), arm.to_string())
}

#[test]
fn a_typo_in_a_doc_starts_two_arms() {
    let test = auto(TYPO, "README.md");
    let plan = test.until_task(waits_for_go).plan.unwrap();
    assert_eq!(plan.loop_choice.runs, "ship");
    let yours = plan.loop_choice.levels.last().unwrap();
    assert_eq!(yours.from, LoopSource::You);
    assert_eq!(yours.name.as_deref(), Some("auto"));
    assert_eq!(plan.found.intent, Intent::Feature);
    assert_eq!(plan.found.area.as_deref(), Some("README.md"));
    assert_eq!(plan.found.stakes, Stakes::Low);
    let left = ["splitter", "tester", "reviewer", "skeptic"];
    assert_eq!(not_needed(&test), left);

    test.press_go();
    test.until_run_has("is: done");
    assert_eq!(test.prompts("reader").len(), 1);
    assert_eq!(test.prompts("writer").len(), 1);
    for arm in left {
        assert!(test.prompts(arm).is_empty(), "{arm} started");
    }
}

#[test]
fn you_add_and_leave_out_arms_and_change_a_model_before_go() {
    let test = auto(TYPO, "README.md");
    test.until_task(waits_for_go);

    let (stage, arm_file) = spot("Test", "tester");
    change(&test, PlanChange::AddArm { stage, arm_file }).unwrap();
    assert_eq!(row(&test, "tester").off, None);

    let (stage, arm_file) = spot("Write", "writer");
    let opus = ModelSetting {
        agent: Some("writer".to_string()),
        name: None,
        effort: None,
    };
    let model = |model| PlanChange::ArmModel {
        stage: stage.clone(),
        arm_file: arm_file.clone(),
        model,
    };
    change(&test, model(Some(opus))).unwrap();
    assert_eq!(row(&test, "writer").model_from, Some(ModelSource::Task));
    change(&test, model(None)).unwrap();
    assert_eq!(row(&test, "writer").model_from, Some(ModelSource::Arm));

    let (stage, arm_file) = spot("Read", "reader");
    let refused = change(&test, PlanChange::LeaveOutArm { stage, arm_file });
    let started = RpcError::plan_changed(PlanChangedReason::ArmStarted);
    assert_eq!(refused.unwrap_err(), started);

    let high = PlanChange::Stakes {
        stakes: Stakes::High,
    };
    change(&test, high).unwrap();
    assert_eq!(test.task().plan.unwrap().found.stakes, Stakes::High);
    assert_eq!(not_needed(&test), ["splitter"]);
    let (stage, arm_file) = spot("Review", "reviewer");
    change(&test, PlanChange::LeaveOutArm { stage, arm_file }).unwrap();
    assert_eq!(not_needed(&test), ["splitter", "reviewer"]);

    test.press_go();
    test.until_run_has("is: done");
    assert_eq!(test.prompts("tester").len(), 1);
    assert_eq!(test.prompts("skeptic").len(), 1);
    assert!(test.prompts("reviewer").is_empty());
}

#[test]
fn another_intent_picks_another_loop() {
    let test = auto("Dark mode for the settings page", "README.md");
    test.until_task(waits_for_go);
    let research = PlanChange::Intent {
        intent: Intent::Research,
    };
    change(&test, research).unwrap();
    let plan = test
        .until_task(|task| {
            task.plan
                .as_ref()
                .is_some_and(|plan| plan.loop_choice.runs == "look")
        })
        .plan
        .unwrap();
    assert_eq!(plan.found.intent, Intent::Research);
    assert_eq!(plan.loop_choice.levels[0].name, None);
    test.until_run_has("is: done");

    let unknown = PlanChange::Intent {
        intent: Intent::Debug,
    };
    let test = auto(TYPO, "README.md");
    test.until_task(waits_for_go);
    let before = test.task();
    assert_eq!(
        change(&test, unknown).unwrap_err().message,
        "No loop is for this. Pick another one."
    );
    assert_eq!(test.task(), before);
}

#[test]
fn a_path_on_the_stakes_list_turns_the_task_high_stakes() {
    let test = auto("Dark mode for the settings page", "auth.rs");
    let task = test.until_task(waits_for_go);
    assert_eq!(task.plan.unwrap().found.stakes, Stakes::Low);
    assert_eq!(not_needed(&test), ["skeptic"]);

    test.press_go();
    test.until_run_has("is: done");
    let plan = test.task().plan.unwrap();
    assert_eq!(plan.found.stakes, Stakes::High);
    let why = plan.stakes_went_up.unwrap();
    assert_eq!(why.path, "auth.rs");
    assert_eq!(why.name, "writer");
    assert_eq!(test.prompts("skeptic").len(), 1);
}

#[test]
fn with_no_loop_for_the_intent_one_arm_starts() {
    let test = auto("The upload shows an error", "README.md");
    test.until_prompted("reader");
    let got = test.arms.app.get_session(&test.arms.session).unwrap();
    assert!(got.task.is_none());
    assert_eq!(got.arms.len(), 1);
}
