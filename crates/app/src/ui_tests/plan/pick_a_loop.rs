use tako_protocol::storage::FileError;
use tako_protocol::task::{LoopCantStartData, WhyNoLoop};
use tako_testkit::sample_loop_with_every_arm_off;

use super::*;
use crate::ui_tests::buttons::{closes_with_the_keyboard, opens_and_closes};

fn loop_file(name: &str) -> Value {
    json!({
        "name": name, "place": {"source": "shipped"},
        "content": {"loop": {
            "shown_name": null, "intent": null, "learning": "auto", "model": null, "entries": [],
        }},
    })
}

fn open_with_loops(task: Option<&Task>, cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(&sample_task("plan-waiting"), Vec::new());
    let mut info = session_info(&sample_task("plan-waiting"), Vec::new());
    info["task"] = json!(task);
    takod.set_reply(method::SESSION_GET, info);
    let files = ["feature", "debug", "refactor"].map(loop_file);
    takod.set_reply(method::LOOP_LIST, json!({"files": files}));
    open(takod, cx)
}

fn cant_start(runs: &str, why: WhyNoLoop) -> RpcError {
    let plan = sample_task("plan-waiting").plan.unwrap();
    let mut loop_choice = plan.loop_choice;
    loop_choice.runs = runs.to_string();
    RpcError::loop_cant_start("No.", LoopCantStartData { loop_choice, why })
}

fn typed(harness: &Harness, cx: &mut TestAppContext) -> String {
    let mut typed = String::new();
    update_view(harness, cx, |view, cx| typed = view.typed(cx));
    typed
}

fn started(harness: &Harness) -> Vec<Value> {
    let sent = harness.takod.sent(method::ARM_START);
    sent.into_iter()
        .map(|params| params["prompt"].clone())
        .collect()
}

#[gpui::test]
fn change_picks_another_loop_for_the_task(cx: &mut TestAppContext) {
    let harness = open_with_loops(Some(&sample_task("plan-waiting")), cx);
    for control in ["change-loop", "pick-another-loop"] {
        harness.click(control, cx);
        assert_eq!(
            harness.takod.sent(method::LOOP_LIST).last(),
            Some(&json!({"folders": [FOLDER]}))
        );
        harness.click("choice-Debug", cx);
        assert!(!harness.is_on_screen("choice-menu", cx));
    }
    let debug = json!({"kind": "loop", "name": "debug"});
    assert_eq!(changes(&harness), [debug.clone(), debug]);
}

#[gpui::test]
fn a_second_click_closes_the_menu(cx: &mut TestAppContext) {
    let harness = open_with_loops(Some(&sample_task("plan-waiting")), cx);
    for control in ["change-loop", "pick-another-loop"] {
        opens_and_closes(&harness, control, "choice-menu", cx);
    }
    harness.click("change-loop", cx);
    harness.click("pick-another-loop", cx);
    assert!(harness.is_on_screen("choice-menu", cx));
}

#[gpui::test]
fn the_loop_that_runs_is_picked_already(cx: &mut TestAppContext) {
    let harness = open_with_loops(Some(&sample_task("plan-waiting")), cx);
    harness.click("change-loop", cx);
    harness.click("choice-Feature", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
    assert!(changes(&harness).is_empty());
    harness.click("change-loop", cx);
    press(&harness, "down enter", cx);
    assert_eq!(changes(&harness).len(), 1);
    harness.click("change-loop", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
}

#[gpui::test]
fn a_change_that_cant_start_says_why_and_keeps_the_plan(cx: &mut TestAppContext) {
    let harness = open_with_loops(Some(&sample_task("plan-waiting")), cx);
    let error = cant_start("debug", WhyNoLoop::Other);
    harness.takod.fail_with(method::TASK_CHANGE_PLAN, error);
    harness.click("change-loop", cx);
    harness.click("choice-Debug", cx);
    assert!(harness.is_on_screen("loop-cant-start", cx));
    assert!(harness.is_on_screen("plan-card", cx));
    assert!(!harness.is_on_screen("open-loop-file", cx));
    assert!(!harness.is_on_screen("composer-error", cx));

    harness.takod.set_reply(method::TASK_CHANGE_PLAN, json!({}));
    harness.click("pick-another-loop-button", cx);
    harness.click("choice-Refactor", cx);
    assert!(!harness.is_on_screen("loop-cant-start", cx));
    let last = changes(&harness).pop().unwrap();
    assert_eq!(last, json!({"kind": "loop", "name": "refactor"}));
    assert!(started(&harness).is_empty());
}

#[gpui::test]
fn a_prompt_whose_loop_cant_start_goes_out_with_another_loop(cx: &mut TestAppContext) {
    let harness = open_with_loops(None, cx);
    let error = FileError {
        path: "/repos/api/.tako/loops/careful.yaml".into(),
        line: Some(14),
        column: None,
        message: "No arm is named reveiwer.".to_string(),
    };
    let refused = cant_start("careful", WhyNoLoop::BrokenFile { error });
    harness.takod.fail_with(method::ARM_START, refused);
    type_in_composer(&harness, "/careful Add retry", cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("loop-cant-start", cx));
    assert!(harness.is_on_screen("open-loop-file", cx));
    assert!(!harness.is_on_screen("composer-error", cx));
    assert_eq!(typed(&harness, cx).trim(), "/careful Add retry");

    let started_arm = json!({"arm": "reader-1"});
    harness.takod.set_reply(method::ARM_START, started_arm);
    harness.click("pick-another-loop-button", cx);
    harness.click("choice-Debug", cx);
    assert_eq!(
        started(&harness),
        ["/careful Add retry", "/debug Add retry"]
    );
    assert!(!harness.is_on_screen("loop-cant-start", cx));
    assert_eq!(typed(&harness, cx), "");
}

#[gpui::test]
fn a_loop_with_every_arm_off_waits_for_you_to_turn_one_on(cx: &mut TestAppContext) {
    let harness = open_with_loops(Some(&sample_loop_with_every_arm_off()), cx);
    assert!(harness.is_on_screen("every-arm-is-off", cx));
    assert!(harness.is_on_screen("loop-line", cx));
    assert!(!harness.is_on_screen("plan-card", cx));
    harness.click("go", cx);
    harness.click("composer-input", cx);
    press(&harness, "cmd-enter", cx);
    assert!(harness.takod.sent(method::TASK_START).is_empty());

    harness.click("pick-another-loop-button", cx);
    harness.click("choice-Debug", cx);
    let debug = json!({"kind": "loop", "name": "debug"});
    assert_eq!(changes(&harness), [debug]);

    send_task(&harness, &sample_task("plan-waiting"), cx);
    assert!(!harness.is_on_screen("every-arm-is-off", cx));
    assert!(harness.is_on_screen("plan-card", cx));
}

#[gpui::test]
fn loops_that_cant_load_say_why(cx: &mut TestAppContext) {
    let harness = open_with_loops(Some(&sample_task("plan-waiting")), cx);
    harness.takod.close_on(method::LOOP_LIST);
    harness.click("change-loop", cx);
    assert!(!harness.is_on_screen("choice-menu", cx));
    assert!(harness.is_on_screen("composer-error", cx));
}

#[gpui::test]
fn enter_or_space_on_the_button_closes_the_menu(cx: &mut TestAppContext) {
    let harness = open_with_loops(Some(&sample_task("plan-waiting")), cx);
    closes_with_the_keyboard(&harness, "change-loop", "choice-menu", 6, cx);
}
