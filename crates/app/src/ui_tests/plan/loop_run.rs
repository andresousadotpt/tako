use gpui::{px, size};
use tako_testkit::{LoopMoment, sample_loop};

use super::*;
use crate::ui_tests::side_pane::narrow::resize;
use crate::ui_tests::side_pane::{bounds, scroll_at};

fn arms() -> Vec<Value> {
    ["writer-1", "writer-2", "tester-1", "reviewer-1"]
        .map(|arm| listed_arm(arm, "claude-code", false))
        .to_vec()
}

fn open_at(moment: LoopMoment, cx: &mut TestAppContext) -> Harness {
    open_task(&sample_loop(moment), arms(), cx)
}

fn went_on(harness: &Harness) -> usize {
    harness.takod.sent(method::TASK_GO_ON).len()
}

#[gpui::test]
fn the_strip_shows_above_the_plan_after_go(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::Running, cx);
    let strip = top_of(&harness, "stage-strip", cx);
    assert!(strip < top_of(&harness, "loop-arms-now", cx));
    assert!(strip < top_of(&harness, "plan-card", cx));
    assert!(!harness.is_on_screen("loop-line", cx));
    assert!(!harness.is_on_screen("loop-go-on", cx));
}

#[gpui::test]
fn a_chip_of_the_strip_picks_its_arm(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::Running, cx);
    harness.click("loop-arm-writer-2", cx);
    update_view(&harness, cx, |view, cx| {
        assert_eq!(view.target(cx), Target::Arm(ArmId("writer-2".to_string())));
    });
}

#[gpui::test]
fn a_gate_goes_on_with_its_button_and_with_its_keys(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::AtAGate, cx);
    harness.click("loop-go-on", cx);
    assert_eq!(
        harness.takod.sent(method::TASK_GO_ON),
        [json!({"session": "retry", "task": "task-1"})]
    );
    harness.click("composer-input", cx);
    press(&harness, "cmd-enter", cx);
    assert_eq!(went_on(&harness), 2);
}

#[gpui::test]
fn the_keys_send_what_you_wrote_and_leave_the_gate_alone(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::AtAGate, cx);
    type_in_composer(&harness, "Look at the tests too", cx);
    press(&harness, "cmd-enter", cx);
    assert_eq!(went_on(&harness), 0);
    assert_eq!(harness.takod.sent(method::ARM_PROMPT).len(), 1);
}

#[gpui::test]
fn the_keys_dont_go_past_a_loop_that_stopped(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::SaidNoTooOften, cx);
    harness.click("composer-input", cx);
    press(&harness, "cmd-enter", cx);
    assert_eq!(went_on(&harness), 0);
    harness.click("loop-go-on", cx);
    assert_eq!(went_on(&harness), 1);
}

#[gpui::test]
fn every_stop_has_a_button_that_goes_on(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::ArmFailed, cx);
    assert!(harness.is_on_screen("loop-arm-failed", cx));
    let moments = [
        LoopMoment::ArmFailed,
        LoopMoment::YouStoppedAnArm,
        LoopMoment::Crashed,
    ];
    for (times, moment) in moments.into_iter().enumerate() {
        send_task(&harness, &sample_loop(moment), cx);
        harness.click("loop-go-on", cx);
        assert_eq!(went_on(&harness), times + 1, "{moment:?}");
    }
}

#[gpui::test]
fn a_loop_that_cant_go_on_says_why(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::Crashed, cx);
    let refusal = RpcError::invalid_request("This loop doesn't wait for you.");
    harness.takod.fail_with(method::TASK_GO_ON, refusal);
    harness.click("loop-go-on", cx);
    assert!(harness.is_on_screen("loop-error", cx));
    assert!(harness.is_on_screen("loop-go-on", cx));
}

#[gpui::test]
fn work_that_goes_back_shows_the_way_and_why(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::SentBack, cx);
    let strip = top_of(&harness, "stage-Write", cx);
    assert!(strip < top_of(&harness, "way-back", cx));
    assert!(top_of(&harness, "way-back", cx) < top_of(&harness, "sent-back", cx));
}

#[gpui::test]
fn done_stages_fold_when_the_window_is_narrow(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::Running, cx);
    resize(&harness, 1_600., cx);
    assert!(harness.is_on_screen("stage-Read", cx));
    resize(&harness, 700., cx);
    assert!(!harness.is_on_screen("stage-Read", cx));
    assert!(harness.is_on_screen("stage-3 done", cx));
    assert!(harness.is_on_screen("stage-Write", cx));
    resize(&harness, 1_600., cx);
    assert!(harness.is_on_screen("stage-Read", cx));
}

#[gpui::test]
fn an_arm_that_handed_over_no_decisions_says_so(cx: &mut TestAppContext) {
    let arms = ["reader-1", "splitter-1", "writer-1"].map(|arm| listed_arm(arm, "codex", false));
    let task = sample_loop(LoopMoment::NoDecisions);
    let harness = open_task(&task, arms.to_vec(), cx);
    assert!(harness.is_on_screen("no-decisions-reader-1", cx));
    assert!(!harness.is_on_screen("no-decisions-splitter-1", cx));
    assert!(!harness.is_on_screen("no-decisions-note-reader-1", cx));
    harness.click("arm-chip-reader-1", cx);
    assert!(harness.is_on_screen("no-decisions-note-reader-1", cx));
    harness.click("arm-chip-splitter-1", cx);
    assert!(harness.is_on_screen("arm-card-splitter-1", cx));
    assert!(!harness.is_on_screen("no-decisions-note-splitter-1", cx));
}

fn scroll_the_thread(harness: &Harness, distance: f32, cx: &mut TestAppContext) {
    let middle = bounds(harness, "transcript", cx).center();
    scroll_at(harness, middle, distance, cx);
}

fn open_a_long_thread(moment: LoopMoment, cx: &mut TestAppContext) -> Harness {
    let harness = open_at(moment, cx);
    make_the_thread_long(&harness, cx);
    harness
}

fn make_the_thread_long(harness: &Harness, cx: &mut TestAppContext) {
    let window = harness.window(cx).into();
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(900.), px(420.)));
    cx.run_until_parked();
    scroll_the_thread(harness, 2000., cx);
}

#[gpui::test]
fn the_strip_stays_in_view_when_you_scroll_past_it(cx: &mut TestAppContext) {
    let harness = open_a_long_thread(LoopMoment::Running, cx);
    assert!(!harness.is_on_screen("strip-in-view", cx));
    scroll_the_thread(&harness, -300., cx);
    assert!(harness.is_on_screen("strip-in-view", cx));
    let thread = bounds(&harness, "transcript", cx);
    let strip = bounds(&harness, "strip-in-view", cx);
    assert_eq!(strip.top(), thread.top());
    assert!(strip.left() < thread.left() && strip.right() > thread.right());
    assert!(!harness.is_on_screen("strip-in-view-continue", cx));
    scroll_the_thread(&harness, 2000., cx);
    assert!(!harness.is_on_screen("strip-in-view", cx));
}

#[gpui::test]
fn the_button_of_a_gate_comes_along(cx: &mut TestAppContext) {
    let harness = open_a_long_thread(LoopMoment::AtAGate, cx);
    scroll_the_thread(&harness, -300., cx);
    harness.click("strip-in-view-continue", cx);
    assert_eq!(went_on(&harness), 1);
}

#[gpui::test]
fn show_goes_back_up_to_why_the_loop_stopped(cx: &mut TestAppContext) {
    let harness = open_a_long_thread(LoopMoment::SaidNoTooOften, cx);
    scroll_the_thread(&harness, -300., cx);
    harness.click("strip-in-view-show", cx);
    assert!(harness.is_on_screen("loop-go-on", cx));
    assert!(!harness.is_on_screen("strip-in-view", cx));
}

#[gpui::test]
fn the_strip_of_a_loop_that_is_done_scrolls_away(cx: &mut TestAppContext) {
    let harness = open_a_long_thread(LoopMoment::NoResult, cx);
    scroll_the_thread(&harness, -300., cx);
    assert!(!harness.is_on_screen("strip-in-view", cx));
}

fn write_at_the_gate(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    harness.click("loop-your-words", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

#[gpui::test]
fn what_you_write_at_a_gate_goes_along_with_continue(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::AtAGate, cx);
    write_at_the_gate(&harness, "A full node splits in two.", cx);
    harness.click("loop-go-on", cx);
    let sent = harness.takod.sent(method::TASK_GO_ON);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["words"], "A full node splits in two.");
}

#[gpui::test]
fn the_keys_continue_from_the_field(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::AtAGate, cx);
    write_at_the_gate(&harness, "One.", cx);
    press(&harness, "enter", cx);
    assert_eq!(went_on(&harness), 0);
    press(&harness, "cmd-enter", cx);
    assert_eq!(harness.takod.sent(method::TASK_GO_ON)[0]["words"], "One.");
}

#[gpui::test]
fn continue_in_the_strip_far_below_sends_what_you_wrote(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::AtAGate, cx);
    write_at_the_gate(&harness, "Two.", cx);
    make_the_thread_long(&harness, cx);
    scroll_the_thread(&harness, -300., cx);
    harness.click("strip-in-view-continue", cx);
    assert_eq!(harness.takod.sent(method::TASK_GO_ON)[0]["words"], "Two.");
}

#[gpui::test]
fn your_words_stay_when_the_loop_cant_go_on(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::AtAGate, cx);
    write_at_the_gate(&harness, "Keep this.", cx);
    let refusal = RpcError::invalid_request("Not now.");
    harness.takod.fail_with(method::TASK_GO_ON, refusal);
    harness.click("loop-go-on", cx);
    harness.click("loop-go-on", cx);
    let sent = harness.takod.sent(method::TASK_GO_ON);
    assert_eq!(sent.last().unwrap()["words"], "Keep this.");
}

#[gpui::test]
fn a_gate_with_no_arm_after_it_has_no_field(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::AtTheLastGate, cx);
    assert!(harness.is_on_screen("loop-go-on", cx));
    assert!(!harness.is_on_screen("loop-your-words", cx));
}

#[gpui::test]
fn after_continue_your_words_stay_under_the_arms(cx: &mut TestAppContext) {
    let harness = open_at(LoopMoment::AfterYourWords, cx);
    let arms = top_of(&harness, "loop-arms-now", cx);
    assert!(arms < top_of(&harness, "loop-what-you-wrote", cx));
    assert!(!harness.is_on_screen("loop-your-words", cx));
}
