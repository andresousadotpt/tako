use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::retro::Retro;
use tako_protocol::task::Task;
use tako_protocol::{RpcError, method};
use tako_testkit::sample_task;

use super::plan::{open_task, press, send_task};
use super::{Harness, listed_arm, type_in_composer};

const LINE: &str = "That a retry can save a write twice.";

fn arms() -> Vec<Value> {
    vec![listed_arm("writer-1", "claude-code", false)]
}

fn with(retro: Option<Retro>) -> Task {
    Task {
        retro,
        ..sample_task("compare-open")
    }
}

fn opens_after_got_it(cx: &mut TestAppContext) -> Harness {
    let harness = open_task(&with(None), arms(), cx);
    assert!(!harness.is_on_screen("retro-card", cx));
    send_task(&harness, &with(Some(Retro::Open)), cx);
    assert!(harness.is_on_screen("retro-card", cx));
    harness
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn replies(harness: &Harness) -> Vec<Value> {
    let sent = harness.takod.sent(method::TASK_RETRO);
    sent.into_iter()
        .map(|params| params["reply"].clone())
        .collect()
}

#[gpui::test]
fn you_type_one_line_and_enter_saves_it(cx: &mut TestAppContext) {
    let harness = opens_after_got_it(cx);
    press(&harness, "enter", cx);
    assert!(replies(&harness).is_empty());
    type_text(&harness, LINE, cx);
    press(&harness, "enter", cx);
    assert_eq!(replies(&harness), [json!({"kind": "save", "text": LINE})]);
    send_task(&harness, &with(Some(Retro::Saved)), cx);
    assert!(!harness.is_on_screen("retro-card", cx));
    assert!(harness.is_on_screen("saved-as-a-note", cx));
}

#[gpui::test]
fn esc_skips_it_and_nothing_stays(cx: &mut TestAppContext) {
    let harness = opens_after_got_it(cx);
    press(&harness, "escape", cx);
    assert_eq!(replies(&harness), [json!({"kind": "skip"})]);
    send_task(&harness, &with(Some(Retro::Over)), cx);
    assert!(!harness.is_on_screen("retro-card", cx));
    assert!(!harness.is_on_screen("saved-as-a-note", cx));
}

#[gpui::test]
fn it_never_takes_the_focus_while_you_type(cx: &mut TestAppContext) {
    let harness = open_task(&with(None), arms(), cx);
    type_in_composer(&harness, "Use a", cx);
    send_task(&harness, &with(Some(Retro::Open)), cx);
    press(&harness, "escape", cx);
    assert!(replies(&harness).is_empty());
}

#[gpui::test]
fn an_old_question_waits_without_the_focus(cx: &mut TestAppContext) {
    let harness = open_task(&with(Some(Retro::Open)), arms(), cx);
    assert!(harness.is_on_screen("retro-card", cx));
    type_text(&harness, "Now add a test", cx);
    press(&harness, "enter", cx);
    assert!(replies(&harness).is_empty());
}

#[gpui::test]
fn a_half_typed_line_stays_when_you_look_at_another_session(cx: &mut TestAppContext) {
    let harness = opens_after_got_it(cx);
    type_text(&harness, LINE, cx);
    harness.click("new-session", cx);
    harness.click("session-retry", cx);
    harness.click("retro-field", cx);
    press(&harness, "enter", cx);
    assert_eq!(replies(&harness), [json!({"kind": "save", "text": LINE})]);
}

#[gpui::test]
fn a_line_that_cant_be_saved_stays(cx: &mut TestAppContext) {
    let harness = opens_after_got_it(cx);
    let error = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::TASK_RETRO, error);
    type_text(&harness, LINE, cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("retro-not-saved", cx));
    press(&harness, "enter", cx);
    assert_eq!(replies(&harness).len(), 2);
}
