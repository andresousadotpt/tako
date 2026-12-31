use gpui::{
    Context, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, Window, point, px,
};
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::buttons::{opens_and_closes, press};
use super::{Harness, session};
use crate::loop_canvas::{LoopCanvas, Picked};

mod moving;

const API: &str = "/Users/example/repos/api";
const PATH: &str = "/Users/example/.tako/loops/careful.yaml";
const TEXT: &str = "name: careful
stages:
    - stage: write
      arms: [writer]
    - gate: check
    - stage: review
      arms: [reviewer]
      on_fail:
          back_to: write
          max: 2
";

fn arm(name: &str, place: Value) -> Value {
    json!({"name": name, "place": place, "content": {"arm": {
        "shown_name": null, "tools": ["read"], "model": null, "replaces": null,
        "stage": null, "changes": [], "writes_plan": false,
    }}})
}

fn arms() -> Value {
    let shipped = || json!({"source": "shipped"});
    let yours = json!({"source": "yours", "path": "/Users/example/.tako/arms/migrator.yaml"});
    json!({"files": [
        arm("writer", shipped()),
        arm("reviewer", shipped()),
        arm("migrator", yours),
        arm("tester", shipped()),
        arm("rollback-check", shipped()),
    ], "off": [], "not_trusted": []})
}

fn stage(name: &str, arms: &[&str], back_to: Option<&str>) -> Value {
    json!({
        "kind": "stage", "name": name, "arms": arms, "runs": "once", "model": null,
        "on_fail": back_to.map(|stage| json!({"stage": stage, "most_times": 2})),
    })
}

fn careful() -> Vec<Value> {
    vec![
        stage("write", &["writer"], None),
        json!({"kind": "check_gate", "text": null}),
        stage("review", &["reviewer"], Some("write")),
    ]
}

fn content(entries: Vec<Value>) -> Value {
    json!({"loop": {
        "shown_name": "Careful", "intent": null, "learning": "auto", "model": null,
        "entries": entries,
    }})
}

fn text(hash: &str, text: &str, entries: Vec<Value>) -> Value {
    json!({
        "path": PATH, "text": text, "hash": hash, "content": content(entries),
        "entry_lines": [{"first": 3, "last": 4}, {"first": 5, "last": 5}, {"first": 6, "last": 10}],
    })
}

fn place() -> Value {
    json!({"source": "yours", "path": PATH})
}

fn listed(name: &str, place: Value) -> Value {
    json!({"name": name, "place": place, "content": content(careful())})
}

fn open(cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("s1", API)]);
    takod.set_reply(method::ARM_FILE_LIST, arms());
    let loops = json!({"files": [
        listed("careful", place()),
        listed("feature", json!({"source": "shipped"})),
    ]});
    takod.set_reply(method::LOOP_LIST, loops);
    takod.set_reply(method::LOOP_READ, text("h1", TEXT, careful()));
    takod.set_reply(method::LOOP_CHANGE, text("h2", TEXT, careful()));
    let harness = Harness::start_with(cx, takod, true);
    harness.click("page-arms-and-loops", cx);
    harness.click("loops-tab", cx);
    harness
}

fn open_careful(cx: &mut TestAppContext) -> Harness {
    let harness = open(cx);
    harness.hover("loop-careful", cx);
    harness.click("edit-careful", cx);
    harness
}

fn change(
    harness: &Harness,
    cx: &mut TestAppContext,
    act: impl FnOnce(&mut LoopCanvas, &mut Window, &mut Context<LoopCanvas>),
) {
    let canvas = canvas(harness, cx);
    harness
        .window(cx)
        .update(cx, |_, window, cx| {
            canvas.update(cx, |canvas, cx| act(canvas, window, cx));
        })
        .unwrap();
    cx.run_until_parked();
}

fn canvas(harness: &Harness, cx: &mut TestAppContext) -> Entity<LoopCanvas> {
    harness
        .window(cx)
        .update(cx, |workspace, _, cx| {
            workspace.arms_page().read(cx).canvas()
        })
        .unwrap()
        .expect("the canvas is open")
}

fn sent(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::LOOP_CHANGE)
}

fn last_change(harness: &Harness) -> Value {
    sent(harness).pop().unwrap()["edit"]["change"].clone()
}

#[gpui::test]
fn edit_opens_the_loop_with_its_stages_gates_and_file(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    let asked = harness.takod.sent(method::LOOP_READ).pop().unwrap();
    assert_eq!(asked, json!({"name": "careful", "place": place()}));
    for part in [
        "stage-write",
        "node-writer",
        "gate-1",
        "stage-review",
        "way-back",
        "file-synced",
        "add-migrator",
    ] {
        assert!(harness.is_on_screen(part, cx), "{part}");
    }
    assert!(!harness.is_on_screen("add-writer", cx));
    harness.click("back-to-the-loops", cx);
    assert!(harness.is_on_screen("loop-careful", cx));
}

#[gpui::test]
fn an_arm_you_drop_on_a_stage_is_saved_at_once(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    change(&harness, cx, |canvas, window, cx| {
        canvas.drop_on_a_stage("migrator", 2, window, cx);
    });
    let sent = sent(&harness).pop().unwrap();
    assert_eq!(sent["hash"], "h1");
    let entry = stage("review", &["reviewer", "migrator"], Some("write"));
    assert_eq!(
        sent["edit"],
        json!({"kind": "change", "change": {"kind": "set", "at": 2, "entry": entry}})
    );
}

#[gpui::test]
fn you_can_drag_an_arm_with_the_mouse(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let held = Some(MouseButton::Left);
    let start = window.debug_bounds("add-migrator").unwrap().center();
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(start + point(px(8.), px(8.)), held, Modifiers::none());
    window.run_until_parked();
    assert!(window.debug_bounds("new-stage").is_some());
    let end = window.debug_bounds("stage-review").unwrap().center();
    window.simulate_mouse_move(end, held, Modifiers::none());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    window.run_until_parked();

    assert_eq!(
        last_change(&harness)["entry"]["arms"],
        json!(["reviewer", "migrator"])
    );
    assert!(!harness.is_on_screen("new-stage", cx));
}

#[gpui::test]
fn the_next_change_waits_for_the_one_before_and_uses_its_hash(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    change(&harness, cx, |canvas, window, cx| {
        canvas.drop_on_a_stage("migrator", 0, window, cx);
        canvas.drop_on_a_stage("migrator", 2, window, cx);
    });
    let hashes: Vec<Value> = sent(&harness)
        .into_iter()
        .map(|sent| sent["hash"].clone())
        .collect();
    assert_eq!(hashes, [json!("h1"), json!("h2")]);
}

#[gpui::test]
fn a_new_stage_is_saved_with_its_first_arm(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    harness.click("add-a-stage", cx);
    assert!(harness.is_on_screen("new-stage", cx));
    press(&harness, "enter", cx);
    assert_eq!(sent(&harness).len(), 0);
    type_text(&harness, "check", cx);
    change(&harness, cx, |canvas, window, cx| {
        canvas.drop_on_the_new_stage("migrator", window, cx);
    });
    assert_eq!(
        last_change(&harness),
        json!({"kind": "add", "at": 3, "entry": stage("check", &["migrator"], None)})
    );
    assert!(!harness.is_on_screen("new-stage", cx));
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx).into();
    VisualTestContext::from_window(window, cx).simulate_input(text);
    cx.run_until_parked();
}

#[gpui::test]
fn escape_leaves_the_new_stage(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    harness.click("add-a-stage", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("new-stage", cx));
    assert!(harness.is_on_screen("loop-canvas-page", cx));
}

#[gpui::test]
fn a_stage_panel_changes_the_field_you_pick(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    change(&harness, cx, |canvas, window, cx| {
        canvas.pick_a_part(Picked::Entry { at: 2 }, window, cx);
    });
    assert!(harness.is_on_screen("loop-panel", cx));
    harness.click("stage-at-most", cx);
    harness.click("choice-3 times", cx);
    assert_eq!(last_change(&harness)["entry"]["on_fail"]["most_times"], 3);
    harness.click("stage-if-it-fails", cx);
    harness.click("choice-Go on", cx);
    assert_eq!(last_change(&harness)["entry"]["on_fail"], Value::Null);
    change(&harness, cx, |canvas, window, cx| {
        canvas.write_the_words("Look for writes that run twice.", window, cx);
    });
    assert_eq!(
        last_change(&harness)["entry"]["prompt"],
        "Look for writes that run twice."
    );
    harness.click("move-back", cx);
    assert_eq!(
        last_change(&harness),
        json!({"kind": "move", "from": 2, "to": 1})
    );
}

#[gpui::test]
fn a_gate_you_add_opens_its_panel(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    let mut with_a_gate = careful();
    with_a_gate.push(json!({"kind": "check_gate", "text": null}));
    let saved = text("h2", TEXT, with_a_gate);
    harness.takod.set_reply(method::LOOP_CHANGE, saved);
    harness.click("add-a-gate", cx);
    assert_eq!(
        last_change(&harness),
        json!({"kind": "add", "at": 3, "entry": {"kind": "check_gate", "text": null}})
    );
    assert!(harness.is_on_screen("words-of-the-loop", cx));
    harness.click("remove-from-the-loop", cx);
    assert_eq!(last_change(&harness), json!({"kind": "remove", "at": 3}));
}

#[gpui::test]
fn a_change_left_out_can_be_done_again(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    harness
        .takod
        .fail_with(method::LOOP_CHANGE, RpcError::loop_changed());
    let now = text("h3", &format!("{TEXT}# mine\n"), careful());
    harness.takod.set_reply(method::LOOP_READ, now);
    change(&harness, cx, |canvas, window, cx| {
        canvas.drop_on_a_stage("migrator", 0, window, cx);
    });
    assert!(harness.is_on_screen("the-change-is-left-out", cx));
    harness
        .takod
        .set_reply(method::LOOP_CHANGE, text("h4", TEXT, careful()));
    harness.click("do-it-again", cx);
    assert_eq!(sent(&harness).pop().unwrap()["hash"], "h3");
    assert!(!harness.is_on_screen("the-change-is-left-out", cx));
}

#[gpui::test]
fn a_refused_change_says_why_and_the_loop_stays(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    harness.takod.fail_with(
        method::LOOP_CHANGE,
        RpcError::invalid_request("review goes back to write, so write must stay."),
    );
    change(&harness, cx, |canvas, window, cx| {
        canvas.pick_a_part(Picked::Entry { at: 0 }, window, cx);
    });
    harness.click("remove-from-the-loop", cx);
    assert!(harness.is_on_screen("the-change-is-refused", cx));
    assert!(harness.is_on_screen("stage-write", cx));
}

#[gpui::test]
fn what_you_type_in_the_file_is_saved_after_a_moment(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    let typed = TEXT.replace("max: 2", "max: 3");
    let saved = text("h2", &typed, careful());
    harness.takod.set_reply(method::LOOP_CHANGE, saved);
    let written = typed.clone();
    change(&harness, cx, move |canvas, window, cx| {
        canvas.type_in_the_file(&written, window, cx);
    });
    assert_eq!(sent(&harness).len(), 0);
    assert!(!harness.is_on_screen("file-synced", cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(600));
    cx.run_until_parked();
    assert_eq!(
        sent(&harness).pop().unwrap()["edit"],
        json!({"kind": "text", "text": typed})
    );
    assert!(harness.is_on_screen("file-synced", cx));
}

#[gpui::test]
fn leaving_the_canvas_saves_what_you_typed(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    let typed = TEXT.replace("max: 2", "max: 4");
    let written = typed.clone();
    change(&harness, cx, move |canvas, window, cx| {
        canvas.type_in_the_file(&written, window, cx);
    });
    harness.click("session-s1", cx);
    assert_eq!(
        sent(&harness).pop().unwrap()["edit"],
        json!({"kind": "text", "text": typed})
    );
}

#[gpui::test]
fn an_arm_with_no_file_shows_as_a_mistake(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    let mut entries = careful();
    entries[2] = stage("review", &["reveiwer"], Some("write"));
    let wrong = TEXT.replace("[reviewer]", "[reveiwer]");
    let saved = text("h2", &wrong, entries);
    harness.takod.set_reply(method::LOOP_CHANGE, saved);
    change(&harness, cx, move |canvas, window, cx| {
        canvas.type_in_the_file(&wrong, window, cx);
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(600));
    cx.run_until_parked();
    assert!(harness.is_on_screen("the-loop-has-a-mistake", cx));
    assert!(harness.is_on_screen("node-reviewer", cx));
    assert!(!harness.is_on_screen("arms-you-can-add", cx));
}

#[gpui::test]
fn a_shipped_loop_offers_a_copy_and_opens_it(cx: &mut TestAppContext) {
    let harness = open(cx);
    let mut shipped = text("h1", TEXT, careful());
    shipped["path"] = Value::Null;
    harness.takod.set_reply(method::LOOP_READ, shipped);
    harness.hover("loop-feature", cx);
    harness.click("edit-feature", cx);
    assert!(harness.is_on_screen("the-loop-is-shipped", cx));
    assert!(!harness.is_on_screen("arms-you-can-add", cx));

    harness.takod.set_reply(
        method::DEFINITION_CREATE,
        json!({"path": "/Users/example/.tako/loops/feature-copy.yaml"}),
    );
    harness.click("copy-the-loop", cx);
    press(&harness, "enter", cx);
    let read = harness.takod.sent(method::LOOP_READ).pop().unwrap();
    assert_eq!(read["name"], "feature-copy");
    assert_eq!(read["place"]["source"], "yours");
    assert!(!harness.is_on_screen("the-loop-is-shipped", cx));
}

#[gpui::test]
fn a_second_click_closes_each_menu(cx: &mut TestAppContext) {
    let harness = open_careful(cx);
    change(&harness, cx, |canvas, window, cx| {
        canvas.pick_a_part(Picked::Entry { at: 2 }, window, cx);
    });
    for button in ["stage-runs", "stage-if-it-fails", "stage-at-most"] {
        opens_and_closes(&harness, button, "choice-menu", cx);
    }
}
