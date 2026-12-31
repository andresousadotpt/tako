use super::*;

const WIDE: &str = "name: careful
stages:
    - stage: write
      arms: [writer]
    - gate: check
    - stage: test
      arms: [tester]
    - stage: review
      arms: [reviewer, rollback-check]
";

fn review(arms: &[&str]) -> Value {
    let mut review = stage("review", arms, Some("write"));
    review["model"] = json!({"name": "opus", "effort": "high"});
    review
}

fn wide() -> Vec<Value> {
    vec![
        stage("write", &["writer"], None),
        json!({"kind": "check_gate", "text": null}),
        stage("test", &["tester"], None),
        review(&["reviewer", "rollback-check"]),
    ]
}

fn moved() -> Vec<Value> {
    vec![
        stage("write", &["writer"], None),
        json!({"kind": "check_gate", "text": null}),
        stage("test", &["tester", "rollback-check"], None),
        review(&["reviewer"]),
    ]
}

fn open_wide(cx: &mut TestAppContext) -> Harness {
    let harness = open(cx);
    let takod = &harness.takod;
    takod.set_reply(method::LOOP_READ, text("h1", WIDE, wide()));
    takod.set_reply(method::LOOP_CHANGE, text("h2", "name: moved\n", moved()));
    harness.hover("loop-careful", cx);
    harness.click("edit-careful", cx);
    harness
}

fn drag(harness: &Harness, from: &'static str, to: &'static str, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let held = Some(MouseButton::Left);
    let start = window.debug_bounds(from).unwrap().center();
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(start + point(px(8.), px(8.)), held, Modifiers::none());
    window.run_until_parked();
    let end = window.debug_bounds(to).unwrap().center();
    window.simulate_mouse_move(end, held, Modifiers::none());
    window.run_until_parked();
}

fn let_go(harness: &Harness, at: &'static str, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let end = window.debug_bounds(at).unwrap().center();
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

fn says(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    let canvas = canvas(harness, cx);
    canvas.read_with(cx, |canvas, _| {
        canvas.says_after_a_move().map(str::to_string)
    })
}

fn last_edit(harness: &Harness) -> Value {
    sent(harness).pop().unwrap()["edit"].clone()
}

fn move_to_test() -> Value {
    json!({"kind": "changes", "changes": [
        {"kind": "set", "at": 2, "entry": stage("test", &["tester", "rollback-check"], None)},
        {"kind": "set", "at": 3, "entry": review(&["reviewer"])},
    ]})
}

#[gpui::test]
fn an_arm_you_drag_moves_to_another_stage_in_one_change(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    drag(&harness, "node-rollback-check", "stage-test", cx);
    assert!(harness.is_on_screen("open-place", cx));
    assert!(harness.is_on_screen("new-stage", cx));
    assert!(!harness.is_on_screen("stage-goes-away", cx));
    let_go(&harness, "stage-test", cx);

    assert_eq!(sent(&harness).len(), 1);
    assert_eq!(last_edit(&harness), move_to_test());
    assert_eq!(
        says(&harness, cx).as_deref(),
        Some("Rollback-check is in Test now. It runs on the agent's default model.")
    );
    assert!(!harness.is_on_screen("open-place", cx));
    assert!(!harness.is_on_screen("arms-you-can-add", cx));
    assert!(!harness.is_on_screen("loop-panel", cx));
}

#[gpui::test]
fn undo_puts_back_the_whole_file(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    drag(&harness, "node-rollback-check", "stage-test", cx);
    let_go(&harness, "stage-test", cx);
    let undone = text("h3", WIDE, wide());
    harness.takod.set_reply(method::LOOP_CHANGE, undone);
    harness.click("undo-the-move", cx);

    let undo = sent(&harness).pop().unwrap();
    assert_eq!(undo["hash"], "h2");
    assert_eq!(undo["edit"], json!({"kind": "text", "text": WIDE}));
    assert!(!harness.is_on_screen("the-arm-moved", cx));
    assert!(harness.is_on_screen("arms-you-can-add", cx));
}

#[gpui::test]
fn command_z_undoes_the_move_once(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    press(&harness, "cmd-z", cx);
    assert_eq!(sent(&harness).len(), 0);
    drag(&harness, "node-rollback-check", "stage-test", cx);
    let_go(&harness, "stage-test", cx);
    press(&harness, "cmd-z", cx);
    press(&harness, "cmd-z", cx);
    assert_eq!(sent(&harness).len(), 2);
    assert_eq!(last_edit(&harness), json!({"kind": "text", "text": WIDE}));
}

#[gpui::test]
fn undo_never_writes_over_a_file_that_changed_since(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    drag(&harness, "node-rollback-check", "stage-test", cx);
    let_go(&harness, "stage-test", cx);
    let by_hand = text("h3", "name: careful # mine\n", moved());
    harness.takod.set_reply(method::LOOP_READ, by_hand);
    harness
        .takod
        .fail_with(method::LOOP_CHANGE, RpcError::loop_changed());
    harness.click("undo-the-move", cx);

    assert!(harness.is_on_screen("the-change-is-refused", cx));
    assert!(!harness.is_on_screen("the-change-is-left-out", cx));
    assert!(!harness.is_on_screen("the-arm-moved", cx));
}

#[gpui::test]
fn where_an_arm_cant_go_nothing_lights_up_and_nothing_changes(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    for place in ["stage-review", "gate-1", "zoom-to-fit"] {
        drag(&harness, "node-rollback-check", place, cx);
        let_go(&harness, place, cx);
        assert_eq!(sent(&harness).len(), 0, "{place}");
        assert!(!harness.is_on_screen("open-place", cx), "{place}");
    }
}

#[gpui::test]
fn escape_while_you_drag_leaves_the_loop_as_it_was(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    drag(&harness, "node-rollback-check", "stage-test", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("open-place", cx));
    let_go(&harness, "stage-test", cx);
    assert_eq!(sent(&harness).len(), 0);
}

#[gpui::test]
fn the_last_arm_takes_its_stage_with_it(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    drag(&harness, "node-tester", "stage-review", cx);
    assert!(harness.is_on_screen("stage-goes-away", cx));
    let_go(&harness, "stage-review", cx);
    let review = review(&["reviewer", "rollback-check", "tester"]);
    assert_eq!(
        last_edit(&harness),
        json!({"kind": "changes", "changes": [
            {"kind": "set", "at": 3, "entry": review}, {"kind": "remove", "at": 2},
        ]})
    );
    let says = says(&harness, cx).unwrap();
    assert!(
        says.starts_with("Tester is in Review. Test is gone. It runs on "),
        "{says}"
    );
}

#[gpui::test]
fn the_last_arm_stays_where_work_comes_back_to(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    drag(&harness, "node-writer", "stage-test", cx);
    assert!(harness.is_on_screen("open-place", cx));
    assert!(!harness.is_on_screen("stage-goes-away", cx));
    let_go(&harness, "stage-test", cx);
    assert!(harness.is_on_screen("the-change-is-refused", cx));
    assert!(harness.is_on_screen("node-writer", cx));
    assert_eq!(sent(&harness).len(), 0);
}

#[gpui::test]
fn the_panel_moves_an_arm_with_no_dragging(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    harness.click("node-rollback-check", cx);
    harness.click("stage-of-the-arm", cx);
    for choice in ["choice-Write", "choice-Test", "choice-Review"] {
        assert!(harness.is_on_screen(choice, cx), "{choice}");
    }
    harness.click("choice-Test", cx);
    assert_eq!(last_edit(&harness), move_to_test());
    assert!(harness.is_on_screen("loop-panel", cx));
    assert!(harness.is_on_screen("the-arm-moved", cx));
}

#[gpui::test]
fn the_keys_reach_the_choice_that_stands_apart(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    harness.click("node-rollback-check", cx);
    harness.click("stage-of-the-arm", cx);
    press(&harness, "down", cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("new-stage", cx));
    assert!(harness.is_on_screen("open-place", cx));
    assert_eq!(sent(&harness).len(), 0);
}

#[gpui::test]
fn an_arm_goes_to_a_new_stage_when_you_press_enter(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    drag(&harness, "node-rollback-check", "new-stage", cx);
    let_go(&harness, "new-stage", cx);
    assert!(harness.is_on_screen("open-place", cx));
    assert_eq!(sent(&harness).len(), 0);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("open-place", cx));

    drag(&harness, "node-rollback-check", "new-stage", cx);
    let_go(&harness, "new-stage", cx);
    press(&harness, "enter", cx);
    let new_stage = stage("rollback-check", &["rollback-check"], None);
    assert_eq!(
        last_edit(&harness),
        json!({"kind": "changes", "changes": [
            {"kind": "add", "at": 4, "entry": new_stage},
            {"kind": "set", "at": 3, "entry": review(&["reviewer"])},
        ]})
    );
    assert!(harness.is_on_screen("the-arm-moved", cx));
}

#[gpui::test]
fn the_notice_goes_when_you_pick_something_else(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    drag(&harness, "node-rollback-check", "stage-test", cx);
    let_go(&harness, "stage-test", cx);
    harness.click("node-writer", cx);
    assert!(!harness.is_on_screen("the-arm-moved", cx));
    assert!(harness.is_on_screen("arms-you-can-add", cx));
}

#[gpui::test]
fn the_notice_names_a_model_only_when_it_changes(cx: &mut TestAppContext) {
    let harness = open_wide(cx);
    drag(&harness, "node-tester", "stage-write", cx);
    let_go(&harness, "stage-write", cx);
    assert_eq!(
        says(&harness, cx).as_deref(),
        Some("Tester is in Write. Test is gone.")
    );
}
