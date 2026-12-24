use std::time::Duration;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::arm::{ArmId, NEW_AGENT_SESSION, WORKTREE};
use tako_protocol::types::NotFoundData;
use tako_protocol::{RpcError, code, method};

use super::failed_arm::{ARM, chip_state, failure, notify};
use super::{Harness, api_session, listed_arm, open_api_session};
use crate::shell;

fn failed_arm(goes_on: bool) -> Value {
    let mut arm = listed_arm(ARM, "codex", false);
    arm["state"] = json!("failed");
    arm["failure"] = failure("The agent quit.");
    arm["goes_on"] = json!(goes_on);
    arm
}

fn session_with_a_failed_arm(cx: &mut TestAppContext) -> Harness {
    open_api_session(vec![failed_arm(true)], cx)
}

fn arm_with_no_worktree() -> Value {
    let mut arm = failed_arm(true);
    arm["worktree"] = json!(null);
    arm["branch"] = json!(null);
    arm
}

#[gpui::test]
fn an_arm_with_no_worktree_shows_its_error_and_both_buttons(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_with_no_worktree()], cx);
    assert!(harness.is_on_screen("failed-api", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Failed"));
    assert!(harness.is_on_screen("ask-an-agent", cx));
    harness.click("start-again", cx);
    assert_eq!(
        harness.takod.sent(method::ARM_START_AGAIN),
        [json!({"arm": ARM})]
    );
    assert!(harness.is_on_screen("starting-again", cx));
    notify(&harness, method::ARM_FAILED, failure("No space left"), cx);
    assert!(!harness.is_on_screen("starting-again", cx));
    assert!(harness.is_on_screen("start-again", cx));
}

fn started() -> Value {
    json!({"arm": ARM, "session": "api", "agent": "codex", "worktree": "/worktrees/codex-1"})
}

#[gpui::test]
fn start_again_shows_a_gray_box_until_the_arm_starts(cx: &mut TestAppContext) {
    let harness = session_with_a_failed_arm(cx);
    assert!(harness.is_on_screen("failed-api", cx));
    harness.click("start-again", cx);
    assert_eq!(
        harness.takod.sent(method::ARM_START_AGAIN),
        [json!({"arm": ARM})]
    );
    assert!(harness.is_on_screen("starting-again", cx));
    assert!(!harness.is_on_screen("start-again", cx));
    assert!(!harness.is_on_screen("ask-an-agent", cx));
    assert!(harness.is_on_screen("working-api", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Starting again…"));
    notify(&harness, method::ARM_STARTED, started(), cx);
    assert!(!harness.is_on_screen("starting-again", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Ready"));
}

#[gpui::test]
fn two_presses_send_one_start(cx: &mut TestAppContext) {
    let harness = session_with_a_failed_arm(cx);
    cx.update(|cx| {
        shell::connection(cx).update(cx, |connection, cx| {
            connection.start_arm_again(ArmId(ARM.to_string()), cx);
            connection.start_arm_again(ArmId(ARM.to_string()), cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::ARM_START_AGAIN), 1);
}

#[gpui::test]
fn a_start_from_another_window_shows_here_too(cx: &mut TestAppContext) {
    let harness = session_with_a_failed_arm(cx);
    let running = api_session(vec![listed_arm(ARM, "codex", false)]);
    notify(&harness, method::SESSION_CHANGED, running, cx);
    assert!(harness.is_on_screen("starting-again", cx));
    notify(&harness, method::ARM_FAILED, failure("No network"), cx);
    assert!(!harness.is_on_screen("starting-again", cx));
    assert!(harness.is_on_screen("start-again", cx));
}

#[gpui::test]
fn a_refusal_shows_under_the_error_and_you_can_press_again(cx: &mut TestAppContext) {
    let harness = session_with_a_failed_arm(cx);
    harness.takod.fail_with(
        method::ARM_START_AGAIN,
        RpcError::new(code::AGENT_NOT_READY, "Claude Code needs Node."),
    );
    harness.click("start-again", cx);
    assert!(harness.is_on_screen("start-refused", cx));
    assert!(harness.is_on_screen("ask-an-agent", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Failed"));
    harness.takod.set_reply(method::ARM_START_AGAIN, json!({}));
    harness.click("start-again", cx);
    assert!(!harness.is_on_screen("start-refused", cx));
    assert!(harness.is_on_screen("starting-again", cx));
}

#[gpui::test]
fn a_gone_worktree_takes_the_button_away(cx: &mut TestAppContext) {
    let harness = session_with_a_failed_arm(cx);
    let gone = NotFoundData {
        kind: WORKTREE.to_string(),
        id: "/worktrees/codex-1".to_string(),
    };
    harness.takod.fail_with(
        method::ARM_START_AGAIN,
        RpcError::new(code::NOT_FOUND, "The worktree is gone.").with_data(gone),
    );
    harness.click("start-again", cx);
    assert!(harness.is_on_screen("start-refused", cx));
    assert!(!harness.is_on_screen("start-again", cx));
    assert!(harness.is_on_screen("ask-an-agent", cx));
}

#[gpui::test]
fn a_failed_turn_has_no_start_again(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm(ARM, "codex", true)], cx);
    let failed = failure("API Error: 500 Internal server error");
    notify(&harness, method::ARM_TURN_FAILED, failed, cx);
    assert!(harness.is_on_screen("ask-an-agent", cx));
    assert!(!harness.is_on_screen("start-again", cx));
}

fn reload_with_no_updates(harness: &Harness, lost: bool, cx: &mut TestAppContext) {
    let history = json!({"updates": [], "lost": lost});
    harness.takod.set_reply(method::ARM_HISTORY, history);
    harness.takod.close();
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
}

#[gpui::test]
fn a_transcript_that_takod_lost_says_why(cx: &mut TestAppContext) {
    let harness = session_with_a_failed_arm(cx);
    assert!(!harness.is_on_screen("empty-transcript", cx));
    reload_with_no_updates(&harness, true, cx);
    assert!(harness.is_on_screen("empty-transcript", cx));
    assert!(harness.is_on_screen("start-again", cx));
}

#[gpui::test]
fn an_arm_that_never_wrote_has_no_lost_transcript(cx: &mut TestAppContext) {
    let harness = session_with_a_failed_arm(cx);
    reload_with_no_updates(&harness, false, cx);
    assert!(!harness.is_on_screen("empty-transcript", cx));
    assert!(harness.is_on_screen("start-again", cx));
}

#[gpui::test]
fn a_new_connection_forgets_a_start_under_way(cx: &mut TestAppContext) {
    let harness = session_with_a_failed_arm(cx);
    harness.click("start-again", cx);
    assert!(harness.is_on_screen("starting-again", cx));
    reload_with_no_updates(&harness, false, cx);
    assert!(!harness.is_on_screen("starting-again", cx));
    assert!(harness.is_on_screen("start-again", cx));
}

#[gpui::test]
fn a_new_agent_session_shows_a_line(cx: &mut TestAppContext) {
    let harness = session_with_a_failed_arm(cx);
    notify(&harness, method::ARM_STARTED, started(), cx);
    let marker = json!({"arm": ARM, "update": {"sessionUpdate": NEW_AGENT_SESSION}});
    notify(&harness, method::ARM_UPDATE, marker, cx);
    assert!(harness.is_on_screen("new-agent-session", cx));
}
