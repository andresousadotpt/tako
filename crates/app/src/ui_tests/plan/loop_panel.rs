use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::task_controls::TaskControls;
use crate::ui_tests::side_pane::narrow::resize;

#[gpui::test]
fn the_loop_panel_is_there_while_the_plan_waits(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    assert!(harness.is_on_screen("loop-panel", cx));
    assert!(!harness.is_on_screen("side-pane", cx));
    let used = top_of(&harness, "used-level", cx);
    assert!(top_of(&harness, "which-loop", cx) < used);
    assert!(used < top_of(&harness, "loop-arms", cx));
    for control in ["pick-another-loop", "undo-off-Skeptic"] {
        assert!(!harness.is_on_screen(control, cx), "{control}");
    }
    send_task(&harness, &sample_task("plan-running"), cx);
    assert!(!harness.is_on_screen("loop-panel", cx));
    assert!(harness.is_on_screen("side-pane", cx));
}

#[gpui::test]
fn the_usual_tabs_show_while_an_arm_writes_the_plan(cx: &mut TestAppContext) {
    let task = plan_in(PlanState::Writing, |_| {});
    let harness = open_task(&task, vec![splitter(true)], cx);
    assert!(!harness.is_on_screen("loop-panel", cx));
    assert!(harness.is_on_screen("side-pane", cx));
}

#[gpui::test]
fn the_controls_of_the_loop_panel_call_back(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let (picking, undoing) = (calls.clone(), calls.clone());
    let controls = TaskControls {
        pick_another_loop: Some(Rc::new(move |_, _, _| {
            picking.borrow_mut().push("pick".to_string());
        })),
        undo_arm_off: Some(Rc::new(move |arm, _, _| {
            undoing.borrow_mut().push(format!("undo {arm}"));
        })),
        ..TaskControls::default()
    };
    update_view(&harness, cx, |view, cx| view.connect_the_task(controls, cx));
    harness.click("pick-another-loop", cx);
    harness.click("undo-off-Skeptic", cx);
    assert_eq!(*calls.borrow(), ["pick", "undo Skeptic"]);
}

#[gpui::test]
fn a_narrow_window_has_a_thread_and_a_loop_tab(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    resize(&harness, 900., cx);
    assert!(harness.is_on_screen("plan-card", cx));
    assert!(!harness.is_on_screen("loop-panel", cx));
    assert!(!harness.is_on_screen("diff-tab", cx));
    harness.click("loop-tab", cx);
    assert!(harness.is_on_screen("loop-panel", cx));
    assert!(!harness.is_on_screen("plan-card", cx));
    harness.click("thread-tab", cx);
    assert!(harness.is_on_screen("plan-card", cx));
    send_task(&harness, &sample_task("plan-running"), cx);
    assert!(!harness.is_on_screen("loop-tab", cx));
    assert!(harness.is_on_screen("diff-tab", cx));
}

#[gpui::test]
fn a_terminal_you_open_takes_the_place_of_the_loop_panel(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    update_view(&harness, cx, |view, cx| {
        let pane = view.side_pane().clone();
        pane.update(cx, |pane, cx| pane.open_terminal(FOLDER.into(), cx));
    });
    assert!(!harness.is_on_screen("loop-panel", cx));
    assert!(harness.is_on_screen("terminal-tab-button", cx));
    send_task(&harness, &sample_task("plan-running"), cx);
    send_task(&harness, &sample_task("plan-waiting"), cx);
    assert!(harness.is_on_screen("loop-panel", cx));
}
