use std::cell::RefCell;
use std::rc::Rc;

use tako_protocol::task::ArmOff;

use super::*;
use crate::task_controls::TaskControls;
use crate::ui_tests::side_pane::narrow::resize;

const USUAL_TABS: [&str; 3] = ["diff-tab", "terminal-tab-button", "files-tab"];

fn terminal() -> Value {
    json!({
        "terminal": "1",
        "session": "retry",
        "folder": FOLDER,
        "arm": null,
        "title": "zsh",
        "program": null,
        "exit": null,
    })
}

fn set_terminals(harness: &Harness, terminals: &[Value], cx: &mut TestAppContext) {
    let changed = json!({"session": "retry", "terminals": terminals});
    harness
        .takod
        .notify_app(method::TERMINAL_CHANGED, Some(changed));
    cx.run_until_parked();
}

fn shown_tabs(harness: &Harness, cx: &mut TestAppContext) -> Vec<&'static str> {
    let mut tabs = vec!["thread-tab", "loop-tab"];
    tabs.extend(USUAL_TABS);
    tabs.retain(|tab| harness.is_on_screen(tab, cx));
    tabs
}

#[gpui::test]
fn the_loop_panel_is_there_while_the_plan_waits(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    assert!(harness.is_on_screen("loop-panel", cx));
    assert!(shown_tabs(&harness, cx).is_empty());
    let used = top_of(&harness, "used-level", cx);
    assert!(top_of(&harness, "which-loop", cx) < used);
    assert!(used < top_of(&harness, "loop-arms", cx));
    for control in ["pick-another-loop", "undo-off-Skeptic"] {
        assert!(!harness.is_on_screen(control, cx), "{control}");
    }
    send_task(&harness, &sample_task("plan-running"), cx);
    assert!(!harness.is_on_screen("loop-panel", cx));
    assert_eq!(shown_tabs(&harness, cx), USUAL_TABS);
}

#[gpui::test]
fn the_usual_tabs_show_while_an_arm_writes_the_plan(cx: &mut TestAppContext) {
    let task = plan_in(PlanState::Writing, |_| {});
    let harness = open_task(&task, vec![splitter(true)], cx);
    assert!(!harness.is_on_screen("loop-panel", cx));
    assert_eq!(shown_tabs(&harness, cx), USUAL_TABS);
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
fn an_arm_that_a_repo_turned_off_has_no_undo(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    let controls = TaskControls {
        undo_arm_off: Some(Rc::new(|_, _, _| {})),
        ..TaskControls::default()
    };
    update_view(&harness, cx, |view, cx| view.connect_the_task(controls, cx));
    assert!(harness.is_on_screen("undo-off-Skeptic", cx));
    let task = plan_in(PlanState::Waiting, |plan| {
        let skeptic = &mut plan.arms[5];
        skeptic.off = Some(ArmOff::Repo(skeptic.repos[0].clone()));
    });
    send_task(&harness, &task, cx);
    assert!(!harness.is_on_screen("undo-off-Skeptic", cx));
}

#[gpui::test]
fn a_narrow_window_has_a_thread_and_a_loop_tab(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    resize(&harness, 900., cx);
    assert!(harness.is_on_screen("plan-card", cx));
    assert_eq!(shown_tabs(&harness, cx), ["thread-tab", "loop-tab"]);
    harness.click("loop-tab", cx);
    assert!(harness.is_on_screen("loop-panel", cx));
    assert!(!harness.is_on_screen("plan-card", cx));
    send_task(&harness, &sample_task("plan-running"), cx);
    assert!(harness.is_on_screen("plan-card", cx));
    assert!(!harness.is_on_screen("loop-tab", cx));
}

#[gpui::test]
fn the_tabs_show_while_the_session_has_a_terminal(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    set_terminals(&harness, &[terminal()], cx);
    let with_the_loop = ["loop-tab", "diff-tab", "terminal-tab-button", "files-tab"];
    assert_eq!(shown_tabs(&harness, cx), with_the_loop);
    assert!(harness.is_on_screen("loop-panel", cx));
    harness.click("diff-tab", cx);
    assert!(!harness.is_on_screen("loop-panel", cx));
    set_terminals(&harness, &[], cx);
    assert!(shown_tabs(&harness, cx).is_empty());
    assert!(harness.is_on_screen("loop-panel", cx));
}

#[gpui::test]
fn a_narrow_window_with_a_terminal_has_five_tabs(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    set_terminals(&harness, &[terminal()], cx);
    resize(&harness, 900., cx);
    assert_eq!(shown_tabs(&harness, cx).len(), 5);
    assert!(harness.is_on_screen("plan-card", cx));
}

#[gpui::test]
fn a_plan_that_arrives_opens_the_loop_tab(cx: &mut TestAppContext) {
    let harness = open_task(&sample_task("plan-running"), Vec::new(), cx);
    set_terminals(&harness, &[terminal()], cx);
    harness.click("files-tab", cx);
    send_task(&harness, &sample_task("plan-waiting"), cx);
    assert!(harness.is_on_screen("loop-panel", cx));
    assert!(harness.is_on_screen("diff-tab", cx));
}

#[gpui::test]
fn after_go_only_the_loop_tab_leaves(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    set_terminals(&harness, &[terminal()], cx);
    harness.click("files-tab", cx);
    send_task(&harness, &sample_task("plan-running"), cx);
    assert_eq!(shown_tabs(&harness, cx), USUAL_TABS);
    assert!(harness.is_on_screen("no-changed-files", cx));
}

#[gpui::test]
fn a_terminal_you_open_shows_in_its_tab(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.takod.close_on(method::TERMINAL_OPEN);
    update_view(&harness, cx, |view, cx| {
        let pane = view.side_pane().clone();
        pane.update(cx, |pane, cx| pane.open_terminal(FOLDER.into(), cx));
    });
    assert!(harness.is_on_screen("terminal-tab", cx));
    assert!(harness.is_on_screen("loop-tab", cx));
}
