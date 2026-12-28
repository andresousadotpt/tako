use gpui::TestAppContext;
use serde_json::json;
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::Harness;

const WHY: &str = "A file in ~/.tako/learner can't be deleted.";

fn open(knows_you: bool, cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_reply(method::LEARNER_STATE, json!({"knows_you": knows_you}));
    let harness = Harness::start_with(cx, takod, true);
    harness.click("open-settings", cx);
    harness.click("settings-search", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "learner model");
    cx.run_until_parked();
    harness
}

fn press_reset(harness: &Harness, cx: &mut TestAppContext) {
    harness.click("reset-learner-model", cx);
    harness.click("reset-now", cx);
}

#[gpui::test]
fn reset_asks_first_then_says_done(cx: &mut TestAppContext) {
    let harness = open(true, cx);
    harness.click("reset-learner-model", cx);
    assert!(harness.is_on_screen("reset-question", cx));
    assert_eq!(harness.calls_to(method::LEARNER_RESET), 0);
    harness.click("reset-now", cx);
    assert_eq!(harness.calls_to(method::LEARNER_RESET), 1);
    assert!(!harness.is_on_screen("reset-question", cx));
    assert!(harness.is_on_screen("learner-model-is-reset", cx));
}

#[gpui::test]
fn cancel_and_escape_reset_nothing(cx: &mut TestAppContext) {
    let harness = open(true, cx);
    harness.click("reset-learner-model", cx);
    harness.click("cancel-reset", cx);
    assert!(!harness.is_on_screen("reset-question", cx));
    harness.click("reset-learner-model", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "escape");
    cx.run_until_parked();
    assert!(!harness.is_on_screen("reset-question", cx));
    assert_eq!(harness.calls_to(method::LEARNER_RESET), 0);
}

#[gpui::test]
fn with_nothing_to_reset_the_button_does_nothing(cx: &mut TestAppContext) {
    let harness = open(false, cx);
    harness.click("reset-learner-model", cx);
    assert!(!harness.is_on_screen("reset-question", cx));
}

#[gpui::test]
fn a_reset_that_fails_can_be_tried_again(cx: &mut TestAppContext) {
    let harness = open(true, cx);
    harness
        .takod
        .fail_with(method::LEARNER_RESET, RpcError::internal(WHY));
    press_reset(&harness, cx);
    assert!(harness.is_on_screen("learner-model-not-reset", cx));
    harness.click("ask-about-the-reset", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).remove(0);
    assert_eq!(asked["source"], json!({"kind": "learner"}));
    assert_eq!(asked["shown"]["output"], json!(WHY));
}

#[gpui::test]
fn try_again_resets_with_no_second_question(cx: &mut TestAppContext) {
    let harness = open(true, cx);
    harness
        .takod
        .fail_with(method::LEARNER_RESET, RpcError::internal(WHY));
    press_reset(&harness, cx);
    harness.click("reset-again", cx);
    assert_eq!(harness.calls_to(method::LEARNER_RESET), 2);
}
