use std::sync::Arc;

use gpui::{Context, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::method;
use tako_protocol::task::{Plan, PlanChangedReason, PlanState, StepState, Task};
use tako_testkit::{FakeTakod, sample_task};

use super::{Harness, listed_arm, ready_agent, session, type_in_composer};
use crate::session_view::{SessionView, Target};

mod found;
mod loop_panel;
mod loop_run;
mod pick_a_loop;

const FOLDER: &str = "/w/sync-service";
const REPOS: [&str; 3] = ["sync-service", "web", "api"];

pub fn session_info(task: &Task, arms: Vec<Value>) -> Value {
    let repos: Vec<Value> = REPOS
        .iter()
        .map(|name| {
            json!({"folder": format!("/w/{name}"), "repo": format!("github.com/example/{name}")})
        })
        .collect();
    json!({
        "session": "retry",
        "folders": [FOLDER],
        "repos": repos,
        "mode": "ask",
        "model": null,
        "arms": arms,
        "task": task,
    })
}

pub fn open_task(task: &Task, arms: Vec<Value>, cx: &mut TestAppContext) -> Harness {
    open(takod_with(task, arms), cx)
}

pub fn takod_with(task: &Task, arms: Vec<Value>) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("retry", FOLDER)]);
    takod.set_reply(method::SESSION_GET, session_info(task, arms));
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod.set_reply(method::ARM_HISTORY, json!({"updates": []}));
    takod
}

pub fn open(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-retry", cx);
    harness
}

pub fn send_task(harness: &Harness, task: &Task, cx: &mut TestAppContext) {
    let changed = json!({"session": "retry", "task": task});
    harness
        .takod
        .notify_app(method::TASK_CHANGED, Some(changed));
    cx.run_until_parked();
}

pub fn press(harness: &Harness, keys: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), keys);
    cx.run_until_parked();
}

fn waiting_plan(cx: &mut TestAppContext) -> Harness {
    open_task(&sample_task("plan-waiting"), Vec::new(), cx)
}

fn splitter(in_turn: bool) -> Value {
    listed_arm("splitter-1", "claude-code", in_turn)
}

fn changes(harness: &Harness) -> Vec<Value> {
    let sent = harness.takod.sent(method::TASK_CHANGE_PLAN);
    sent.into_iter()
        .map(|params| params["change"].clone())
        .collect()
}

fn top_of(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) -> Pixels {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("nothing on screen is named {selector}"))
        .top()
}

fn drag(harness: &Harness, from: &'static str, to: &'static str, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let start = window.debug_bounds(from).unwrap().center();
    let end = window.debug_bounds(to).unwrap().center();
    let held = Some(MouseButton::Left);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(start + (end - start) * 0.5, held, Modifiers::none());
    window.simulate_mouse_move(end, held, Modifiers::none());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn update_view(
    harness: &Harness,
    cx: &mut TestAppContext,
    change: impl FnOnce(&mut SessionView, &mut Context<SessionView>),
) {
    harness
        .window(cx)
        .update(cx, |workspace, _, cx| {
            workspace.session_view().update(cx, change);
        })
        .unwrap();
    cx.run_until_parked();
}

fn focus_step(harness: &Harness, step: &'static str, cx: &mut TestAppContext) {
    harness.click(step, cx);
    press(harness, "escape", cx);
}

#[gpui::test]
fn a_task_with_no_arm_shows_its_plan_in_place_of_the_first_question(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    assert!(harness.is_on_screen("plan-card", cx));
    assert!(harness.is_on_screen("loop-line", cx));
    assert!(!harness.is_on_screen("new-arm-state", cx));
}

#[gpui::test]
fn a_session_with_no_task_looks_as_before(cx: &mut TestAppContext) {
    let harness = super::open_api_session(Vec::new(), cx);
    assert!(harness.is_on_screen("new-arm-state", cx));
    assert!(!harness.is_on_screen("plan-card", cx));
    assert!(!harness.is_on_screen("go-in-the-top-bar", cx));
}

#[gpui::test]
fn the_plan_comes_before_the_transcript(cx: &mut TestAppContext) {
    let task = sample_task("plan-waiting");
    let harness = open_task(&task, vec![splitter(false)], cx);
    let plan = top_of(&harness, "plan-card", cx);
    assert!(plan < top_of(&harness, "arm-chips", cx));
}

#[gpui::test]
fn a_dragged_step_keeps_its_place_until_takod_answers(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    drag(&harness, "handle-s4", "step-s1", cx);
    let expected = json!({"kind": "move", "step": "s4", "after": null});
    assert_eq!(changes(&harness), [expected]);
    assert!(top_of(&harness, "step-s4", cx) < top_of(&harness, "step-s1", cx));
}

#[gpui::test]
fn a_move_that_takod_refuses_goes_back(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    let refusal = RpcError::plan_changed(PlanChangedReason::StepStarted);
    harness.takod.fail_with(method::TASK_CHANGE_PLAN, refusal);
    drag(&harness, "handle-s4", "step-s1", cx);
    assert!(top_of(&harness, "step-s4", cx) > top_of(&harness, "step-s1", cx));
    assert!(harness.is_on_screen("plan-trouble", cx));
    harness.takod.set_reply(method::TASK_CHANGE_PLAN, json!({}));
    drag(&harness, "handle-s4", "step-s1", cx);
    assert!(!harness.is_on_screen("plan-trouble", cx));
}

#[gpui::test]
fn a_line_shows_where_a_dragged_step_lands(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let handle = window.debug_bounds("handle-s4").unwrap().center();
    let target = window.debug_bounds("step-s2").unwrap();
    let held = Some(MouseButton::Left);
    window.simulate_mouse_down(handle, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(target.center(), held, Modifiers::none());
    window.simulate_mouse_move(target.center(), held, Modifiers::none());
    window.run_until_parked();
    let line = window.debug_bounds("drop-line").unwrap().top();
    assert_eq!(line, window.debug_bounds("step-s2").unwrap().top());
    window.simulate_mouse_up(target.center(), MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    assert!(window.debug_bounds("drop-line").is_none());
}

#[gpui::test]
fn enter_saves_the_new_text_of_a_step(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.click("step-s2", cx);
    assert!(harness.is_on_screen("step-edit", cx));
    assert!(!harness.is_on_screen("step-s2", cx));
    press(&harness, "cmd-a", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "Send a key");
    press(&harness, "enter", cx);
    let expected = json!({
        "kind": "edit",
        "step": "s2",
        "text": "Send a key",
        "repo": "github.com/example/sync-service",
    });
    assert_eq!(changes(&harness), [expected]);
    assert!(!harness.is_on_screen("step-edit", cx));
}

fn plan_with_a_step(text: &str) -> Task {
    let mut task = sample_task("plan-waiting");
    let steps = &mut task.plan.as_mut().unwrap().steps;
    let second = steps.iter_mut().find(|step| step.step.0 == "s2");
    second.unwrap().text = text.to_string();
    task
}

#[gpui::test]
fn a_step_with_hidden_characters_says_so_until_you_remove_them(cx: &mut TestAppContext) {
    let harness = open_task(&plan_with_a_step("Send\u{200b} a key"), Vec::new(), cx);
    harness.click("step-s2", cx);
    assert!(harness.is_on_screen("step-hidden-characters", cx));
    press(&harness, "cmd-a", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "Send a key");
    cx.run_until_parked();
    assert!(!harness.is_on_screen("step-hidden-characters", cx));
}

#[gpui::test]
fn a_saved_step_keeps_the_characters_it_had(cx: &mut TestAppContext) {
    let harness = open_task(&plan_with_a_step("Send\u{200b} a key"), Vec::new(), cx);
    harness.click("step-s2", cx);
    press(&harness, "end", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "s");
    press(&harness, "enter", cx);
    assert_eq!(changes(&harness)[0]["text"], "Send\u{200b} a keys");
}

#[gpui::test]
fn a_step_moves_to_the_repo_you_pick(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.click("step-s2", cx);
    harness.click("step-repo", cx);
    harness.click("step-repo-web", cx);
    assert!(!harness.is_on_screen("step-repos", cx));
    press(&harness, "enter", cx);
    assert_eq!(changes(&harness)[0]["repo"], "github.com/example/web");
}

#[gpui::test]
fn a_step_can_be_for_every_repo(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.click("step-s2", cx);
    harness.click("step-repo", cx);
    harness.click("step-repo-All repos", cx);
    press(&harness, "enter", cx);
    assert_eq!(changes(&harness)[0]["repo"], Value::Null);
}

#[gpui::test]
fn escape_leaves_a_step_as_it_was(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.click("step-s2", cx);
    press(&harness, "x escape", cx);
    assert!(harness.is_on_screen("step-s2", cx));
    assert_eq!(changes(&harness), Vec::<Value>::new());
}

#[gpui::test]
fn an_edit_that_fails_stays_open(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    let refusal = RpcError::plan_changed(PlanChangedReason::StepStarted);
    harness.takod.fail_with(method::TASK_CHANGE_PLAN, refusal);
    harness.click("step-s2", cx);
    press(&harness, "x enter", cx);
    assert!(harness.is_on_screen("step-edit", cx));
    assert!(harness.is_on_screen("plan-trouble", cx));
    press(&harness, "enter", cx);
    assert_eq!(changes(&harness).len(), 2);
}

#[gpui::test]
fn a_new_step_goes_last(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.click("add-step", cx);
    assert!(top_of(&harness, "step-edit", cx) > top_of(&harness, "step-s4", cx));
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "Update the docs");
    press(&harness, "enter", cx);
    let expected = json!({
        "kind": "add",
        "text": "Update the docs",
        "repo": null,
        "after": "s4",
    });
    assert_eq!(changes(&harness), [expected]);
}

#[gpui::test]
fn the_keyboard_moves_edits_and_skips_the_step_with_the_focus(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    focus_step(&harness, "step-s2", cx);
    press(&harness, "alt-up", cx);
    press(&harness, "backspace", cx);
    assert_eq!(
        changes(&harness),
        [
            json!({"kind": "move", "step": "s2", "after": "s1"}),
            json!({"kind": "skip", "step": "s2"}),
        ]
    );
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("step-edit", cx));
}

#[gpui::test]
fn tab_reaches_the_next_step(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    focus_step(&harness, "step-s1", cx);
    press(&harness, "tab backspace", cx);
    assert_eq!(changes(&harness), [json!({"kind": "skip", "step": "s3"})]);
    press(&harness, "shift-tab backspace", cx);
    assert_eq!(changes(&harness)[1], json!({"kind": "skip", "step": "s1"}));
}

#[gpui::test]
fn shift_tab_goes_from_the_composer_to_the_plan(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    harness.click("composer-input", cx);
    press(&harness, "shift-tab shift-tab shift-tab backspace", cx);
    assert_eq!(changes(&harness), [json!({"kind": "skip", "step": "s4"})]);
}

#[gpui::test]
fn skip_shows_on_hover_and_undo_stays(cx: &mut TestAppContext) {
    let mut task = sample_task("plan-waiting");
    task.plan.as_mut().unwrap().steps[0].state = StepState::Skipped;
    let harness = open_task(&task, Vec::new(), cx);
    assert!(harness.is_on_screen("skip-s1", cx));
    assert!(!harness.is_on_screen("skip-s2", cx));
    harness.click("skip-s1", cx);
    harness.hover("step-s2", cx);
    harness.click("skip-s2", cx);
    assert!(!harness.is_on_screen("step-edit", cx));
    assert_eq!(
        changes(&harness),
        [
            json!({"kind": "restore", "step": "s1"}),
            json!({"kind": "skip", "step": "s2"}),
        ]
    );
}

#[gpui::test]
fn go_sends_the_revision_you_saw(cx: &mut TestAppContext) {
    let expected = json!({"session": "retry", "task": "task-1", "revision": 2});
    for go in ["go", "go-in-the-top-bar"] {
        let harness = waiting_plan(cx);
        harness.click(go, cx);
        assert_eq!(
            harness.takod.sent(method::TASK_START),
            std::slice::from_ref(&expected)
        );
    }
}

#[gpui::test]
fn after_go_the_card_shows_where_each_step_is(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    send_task(&harness, &sample_task("plan-running"), cx);
    assert!(harness.is_on_screen("plan-card", cx));
    assert!(!harness.is_on_screen("loop-line", cx));
    assert!(!harness.is_on_screen("go", cx));
    assert!(!harness.is_on_screen("go-in-the-top-bar", cx));
}

#[gpui::test]
fn go_needs_a_step_to_run(cx: &mut TestAppContext) {
    let mut task = sample_task("plan-waiting");
    for step in &mut task.plan.as_mut().unwrap().steps {
        step.state = StepState::Skipped;
    }
    let harness = open_task(&task, Vec::new(), cx);
    harness.click("go", cx);
    assert_eq!(harness.takod.sent(method::TASK_START), Vec::<Value>::new());
}

#[gpui::test]
fn cmd_enter_is_go_while_the_composer_is_empty(cx: &mut TestAppContext) {
    let task = sample_task("plan-waiting");
    let harness = open_task(&task, vec![splitter(false)], cx);
    type_in_composer(&harness, "Skip the banner", cx);
    press(&harness, "cmd-enter", cx);
    assert_eq!(harness.takod.sent(method::TASK_START), Vec::<Value>::new());
    assert_eq!(
        harness.takod.sent(method::ARM_PROMPT),
        [json!({"arm": "splitter-1", "prompt": "Skip the banner"})]
    );
    press(&harness, "cmd-enter", cx);
    assert_eq!(harness.takod.sent(method::TASK_START).len(), 1);
}

#[gpui::test]
fn cmd_enter_is_go_from_a_step_too(cx: &mut TestAppContext) {
    let harness = waiting_plan(cx);
    focus_step(&harness, "step-s2", cx);
    press(&harness, "cmd-enter", cx);
    assert_eq!(harness.takod.sent(method::TASK_START).len(), 1);
}

#[gpui::test]
fn the_composer_sends_to_the_arm_that_wrote_the_plan(cx: &mut TestAppContext) {
    let task = sample_task("plan-waiting");
    let arms = vec![
        listed_arm("reader-1", "claude-code", false),
        splitter(false),
    ];
    let harness = open_task(&task, arms, cx);
    type_in_composer(&harness, "Web first", cx);
    press(&harness, "enter", cx);
    let sent = harness.takod.sent(method::ARM_PROMPT);
    assert_eq!(sent[0]["arm"], "splitter-1");
}

fn plan_in(state: PlanState, change: impl FnOnce(&mut Plan)) -> Task {
    let mut task = sample_task("plan-waiting");
    let plan = task.plan.as_mut().unwrap();
    plan.state = state;
    change(plan);
    task
}

fn no_go(harness: &Harness, cx: &mut TestAppContext) {
    harness.click("go-in-the-top-bar", cx);
    press(harness, "cmd-enter", cx);
    assert_eq!(harness.takod.sent(method::TASK_START), Vec::<Value>::new());
}

#[gpui::test]
fn you_cant_change_a_plan_that_is_being_written(cx: &mut TestAppContext) {
    let task = plan_in(PlanState::Writing, |_| {});
    let harness = open_task(&task, vec![splitter(true)], cx);
    assert!(harness.is_on_screen("plan-card", cx));
    for gone in ["step-s1", "handle-s1", "add-step", "go", "loop-line"] {
        assert!(!harness.is_on_screen(gone, cx), "{gone}");
    }
    no_go(&harness, cx);
}

#[gpui::test]
fn a_stopped_plan_goes_on_with_its_steps(cx: &mut TestAppContext) {
    let harness = open_task(&plan_in(PlanState::Stopped, |_| {}), Vec::new(), cx);
    for gone in ["step-s1", "add-step", "go"] {
        assert!(!harness.is_on_screen(gone, cx), "{gone}");
    }
    no_go(&harness, cx);
    harness.click("use-steps", cx);
    assert_eq!(changes(&harness), [json!({"kind": "use_steps"})]);
}

#[gpui::test]
fn try_again_in_a_stopped_plan_asks_for_a_new_one(cx: &mut TestAppContext) {
    let no_steps = plan_in(PlanState::Stopped, |plan| plan.steps.clear());
    for task in [plan_in(PlanState::Stopped, |_| {}), no_steps] {
        let harness = open_task(&task, Vec::new(), cx);
        harness.click("try-again", cx);
        assert_eq!(changes(&harness), [json!({"kind": "try_again"})]);
    }
}

#[gpui::test]
fn a_stopped_plan_with_no_step_takes_your_first_one(cx: &mut TestAppContext) {
    let task = plan_in(PlanState::Stopped, |plan| plan.steps.clear());
    let harness = open_task(&task, Vec::new(), cx);
    assert!(!harness.is_on_screen("use-steps", cx));
    assert!(!harness.is_on_screen("no-steps", cx));
    harness.click("add-step", cx);
    press(&harness, "x enter", cx);
    let change = &changes(&harness)[0];
    assert_eq!(change["kind"], "add");
    assert_eq!(change["after"], Value::Null);
}

#[gpui::test]
fn a_plan_with_no_steps_says_why_and_can_go(cx: &mut TestAppContext) {
    let mut task = plan_in(PlanState::Waiting, |plan| {
        plan.steps.clear();
        plan.by = None;
    });
    let harness = open_task(&task, Vec::new(), cx);
    assert!(harness.is_on_screen("no-steps", cx));
    harness.click("add-step", cx);
    assert!(!harness.is_on_screen("no-steps", cx));
    press(&harness, "escape", cx);
    harness.click("go", cx);
    assert_eq!(harness.takod.sent(method::TASK_START).len(), 1);
    task.plan.as_mut().unwrap().state = PlanState::Approved;
    send_task(&harness, &task, cx);
    assert!(!harness.is_on_screen("plan-card", cx));
}

#[gpui::test]
fn with_nobody_to_tell_the_composer_is_off(cx: &mut TestAppContext) {
    let task = sample_task("plan-waiting");
    let reader = listed_arm("reader-1", "claude-code", false);
    let mut stopped = splitter(false);
    stopped["state"] = json!("stopped");
    let harness = open_task(&task, vec![reader, stopped], cx);
    type_in_composer(&harness, "Web first", cx);
    press(&harness, "enter", cx);
    assert_eq!(harness.takod.sent(method::ARM_PROMPT), Vec::<Value>::new());
    press(&harness, "cmd-enter", cx);
    assert_eq!(harness.takod.sent(method::TASK_START).len(), 1);
}

#[gpui::test]
fn after_go_you_still_change_a_step_that_waits(cx: &mut TestAppContext) {
    let mut task = sample_task("plan-running");
    let steps = &mut task.plan.as_mut().unwrap().steps;
    let mut last = steps[3].clone();
    last.step.0 = "s5".to_string();
    steps.push(last);
    let harness = open_task(&task, Vec::new(), cx);
    assert!(!harness.is_on_screen("handle-s4", cx));
    harness.hover("step-s4", cx);
    harness.click("skip-s4", cx);
    drag_after_go(&harness, cx);
    harness.click("step-s5", cx);
    assert!(harness.is_on_screen("step-edit", cx));
    assert_eq!(
        changes(&harness),
        [
            json!({"kind": "skip", "step": "s4"}),
            json!({"kind": "move", "step": "s5", "after": "s3"}),
        ]
    );
}

fn drag_after_go(harness: &Harness, cx: &mut TestAppContext) {
    harness.hover("step-s5", cx);
    drag(harness, "handle-s5", "step-s4", cx);
}

#[gpui::test]
fn after_go_a_step_that_started_stays_as_it_is(cx: &mut TestAppContext) {
    let harness = open_task(&sample_task("plan-running"), Vec::new(), cx);
    for started in ["step-s1", "step-s2", "step-s3"] {
        assert!(!harness.is_on_screen(started, cx), "{started}");
    }
    assert!(harness.is_on_screen("step-s4", cx));
}
