use gpui::TestAppContext;
use serde_json::json;
use tako_protocol::arm::ArmId;
use tako_protocol::method;

use super::{
    Harness, api_session, listed_arm, open_api_session, open_api_session_with, ready_agent,
};
use crate::labels::Composer;
use crate::session_view::Target;

fn attached_arm(arm: &str, agent: &str) -> serde_json::Value {
    let mut attached = listed_arm(arm, agent, false);
    attached["state"] = json!("attached");
    attached
}

fn chip_state(harness: &Harness, arm: &str, cx: &mut TestAppContext) -> Option<String> {
    let arm = ArmId(arm.to_string());
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).chip_state(&arm, cx)
        })
        .unwrap()
}

fn composer_of(harness: &Harness, arm: &str, cx: &mut TestAppContext) -> Option<Composer> {
    let arm = ArmId(arm.to_string());
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_of(&arm, cx)
        })
        .unwrap()
}

fn picked(harness: &Harness, cx: &mut TestAppContext) -> Option<Target> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).picked().cloned()
        })
        .unwrap()
}

fn clipboard(cx: &mut TestAppContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

fn change_arms(harness: &Harness, arms: Vec<serde_json::Value>, cx: &mut TestAppContext) {
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(api_session(arms)));
    cx.run_until_parked();
}

#[gpui::test]
fn attach_copies_the_command_and_leaves_the_arm_unselected(cx: &mut TestAppContext) {
    let harness = open_api_session(
        vec![
            listed_arm("claude-code-1", "claude-code", false),
            listed_arm("claude-code-2", "claude-code", false),
        ],
        cx,
    );
    harness.hover("arm-chip-claude-code-2", cx);
    assert!(!harness.is_on_screen("attach-copied-claude-code-2", cx));
    harness.click("attach-claude-code-2", cx);
    assert_eq!(clipboard(cx).as_deref(), Some("tako attach api"));
    assert!(harness.is_on_screen("attach-copied-claude-code-2", cx));
    assert!(!harness.is_on_screen("attach-copied-claude-code-1", cx));
    assert_eq!(picked(&harness, cx), None);
    assert_eq!(harness.calls_to(method::ARM_ATTACH), 0);
}

#[gpui::test]
fn attach_is_off_for_an_agent_that_cant_attach(cx: &mut TestAppContext) {
    let mut no_attach = ready_agent("codex");
    no_attach["attach"] = json!(false);
    let harness = open_api_session_with(
        vec![listed_arm("codex-1", "codex", false)],
        vec![ready_agent("claude-code"), no_attach],
        cx,
    );
    harness.hover("arm-chip-codex-1", cx);
    harness.click("attach-codex-1", cx);
    assert_eq!(clipboard(cx), None);
    assert!(!harness.is_on_screen("attach-copied-codex-1", cx));
    assert_eq!(picked(&harness, cx), None);
}

#[gpui::test]
fn an_attached_arm_turns_the_composer_off_until_it_detaches(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("claude-code-1", "claude-code", false)], cx);
    harness.hover("arm-chip-claude-code-1", cx);
    harness.click("attach-claude-code-1", cx);

    change_arms(
        &harness,
        vec![attached_arm("claude-code-1", "claude-code")],
        cx,
    );
    assert_eq!(
        chip_state(&harness, "claude-code-1", cx).as_deref(),
        Some("Open in claude-code's CLI")
    );
    assert_eq!(
        composer_of(&harness, "claude-code-1", cx),
        Some(Composer::Off("Exit the CLI to use this arm in tako."))
    );
    assert!(!harness.is_on_screen("attach-claude-code-1", cx));
    assert!(!harness.is_on_screen("stop-claude-code-1", cx));
    assert!(!harness.is_on_screen("attach-copied-claude-code-1", cx));

    change_arms(
        &harness,
        vec![listed_arm("claude-code-1", "claude-code", false)],
        cx,
    );
    assert_eq!(
        chip_state(&harness, "claude-code-1", cx).as_deref(),
        Some("Ready")
    );
    assert_eq!(
        composer_of(&harness, "claude-code-1", cx),
        Some(Composer::Free)
    );
    assert!(harness.is_on_screen("attach-claude-code-1", cx));
    assert!(!harness.is_on_screen("attach-copied-claude-code-1", cx));
}

#[gpui::test]
fn a_session_opened_with_an_attached_arm_shows_it_attached(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![attached_arm("claude-code-1", "claude-code")], cx);
    harness.hover("arm-chip-claude-code-1", cx);
    assert!(harness.is_on_screen("arm-card-claude-code-1", cx));
    assert_eq!(
        chip_state(&harness, "claude-code-1", cx).as_deref(),
        Some("Open in claude-code's CLI")
    );
    assert!(!harness.is_on_screen("attach-claude-code-1", cx));
    assert!(!harness.is_on_screen("composer-error", cx));
}
