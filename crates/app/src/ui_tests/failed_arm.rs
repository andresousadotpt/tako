use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::method;

use super::{Harness, listed_arm, open_api_session};

pub const ARM: &str = "codex-1";

pub fn failure(message: &str) -> Value {
    json!({
        "arm": ARM,
        "code": -32603,
        "message": message,
        "stderr": "exit 9",
        "at": "2026-12-21T09:42:00Z",
    })
}

fn working_arm(cx: &mut TestAppContext) -> Harness {
    open_api_session(vec![listed_arm(ARM, "codex", true)], cx)
}

pub fn notify(harness: &Harness, method: &str, params: Value, cx: &mut TestAppContext) {
    harness.takod.notify_app(method, Some(params));
    cx.run_until_parked();
}

pub fn chip_state(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    let arm = ArmId(ARM.to_string());
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).chip_state(&arm, cx)
        })
        .unwrap()
}

#[gpui::test]
fn a_failed_turn_shows_its_error_until_the_next_turn(cx: &mut TestAppContext) {
    let harness = working_arm(cx);
    let failed = failure("API Error: 500 Internal server error");
    notify(&harness, method::ARM_TURN_FAILED, failed, cx);
    assert!(harness.is_on_screen("ask-an-agent", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Ready"));
    notify(
        &harness,
        method::ARM_TURN_STARTED,
        json!({ "arm": ARM }),
        cx,
    );
    assert!(!harness.is_on_screen("ask-an-agent", cx));
}

#[gpui::test]
fn an_arm_that_is_gone_is_failed_until_it_stops(cx: &mut TestAppContext) {
    let harness = working_arm(cx);
    notify(&harness, method::ARM_FAILED, failure("The agent quit."), cx);
    assert!(harness.is_on_screen("ask-an-agent", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Failed"));
    notify(&harness, method::ARM_STOPPED, json!({ "arm": ARM }), cx);
    assert!(!harness.is_on_screen("ask-an-agent", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Stopped"));
}

#[gpui::test]
fn a_failed_arm_from_the_session_shows_its_error(cx: &mut TestAppContext) {
    let mut arm = listed_arm(ARM, "codex", false);
    arm["state"] = json!("failed");
    arm["failure"] = failure("The agent quit.");
    let harness = open_api_session(vec![arm], cx);
    assert!(harness.is_on_screen("ask-an-agent", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Failed"));
}
