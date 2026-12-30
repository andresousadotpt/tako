use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::{code, method};

use super::failed_arm::{ARM, chip_state, failure, notify};
use super::{Harness, api_session, listed_arm, open_api_session_with, ready_agent};

fn waiting_arm() -> Value {
    let mut arm = listed_arm(ARM, "codex", false);
    arm["waits_for_fetch"] = json!(true);
    arm
}

fn agent(name: &str, state: &str) -> Value {
    let mut agent = ready_agent(name);
    agent["state"] = json!(state);
    agent
}

fn not_ready_failure() -> Value {
    let mut failed = failure("npm gave no answer. Check your network.");
    failed["code"] = json!(code::AGENT_NOT_READY);
    failed["stderr"] = json!("npm error code ENOTFOUND");
    failed
}

fn arm_whose_agent_didnt_come() -> Value {
    let mut arm = listed_arm(ARM, "codex", false);
    arm["state"] = json!("failed");
    arm["failure"] = not_ready_failure();
    arm
}

fn open(arm: Value, claude_code: &str, cx: &mut TestAppContext) -> Harness {
    let agents = vec![
        agent("claude-code", claude_code),
        agent("codex", "needs_fetch"),
    ];
    open_api_session_with(vec![arm], agents, cx)
}

#[gpui::test]
fn your_first_message_shows_the_agent_getting_ready_until_it_starts(cx: &mut TestAppContext) {
    let harness = open(waiting_arm(), "ready", cx);
    assert!(harness.is_on_screen("getting-ready", cx));
    assert!(harness.is_on_screen("fetch-progress", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Getting ready"));
    let progress = json!({"agent": "codex", "bytes": 5_000_000, "total_bytes": 15_000_000});
    notify(&harness, method::AGENT_FETCHING, progress, cx);
    assert!(harness.is_on_screen("getting-ready", cx));
    let started = api_session(vec![listed_arm(ARM, "codex", true)]);
    notify(&harness, method::SESSION_CHANGED, started, cx);
    assert!(!harness.is_on_screen("getting-ready", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Working"));
}

#[gpui::test]
fn try_again_starts_the_same_arm(cx: &mut TestAppContext) {
    let harness = open(arm_whose_agent_didnt_come(), "not_installed", cx);
    assert!(harness.is_on_screen("agent-not-ready", cx));
    assert!(!harness.is_on_screen("start-again", cx));
    harness.click("try-again", cx);
    assert_eq!(
        harness.takod.sent(method::ARM_START_AGAIN),
        [json!({"arm": ARM})]
    );
    notify(
        &harness,
        method::SESSION_CHANGED,
        api_session(vec![waiting_arm()]),
        cx,
    );
    assert!(harness.is_on_screen("getting-ready", cx));
}

#[gpui::test]
fn show_details_opens_and_closes_what_npm_said(cx: &mut TestAppContext) {
    let harness = open(arm_whose_agent_didnt_come(), "ready", cx);
    assert!(!harness.is_on_screen("fetch-details", cx));
    harness.click("show-details", cx);
    assert!(harness.is_on_screen("fetch-details", cx));
    harness.click("show-details", cx);
    assert!(!harness.is_on_screen("fetch-details", cx));
}

#[gpui::test]
fn another_ready_agent_can_take_your_message(cx: &mut TestAppContext) {
    let harness = open(arm_whose_agent_didnt_come(), "ready", cx);
    harness.click("use-another-agent", cx);
    let started = harness.takod.sent(method::ARM_START);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["agent"], "claude-code");
    assert_eq!(started[0]["prompt"], "Add retry with backoff.");
}

#[gpui::test]
fn with_no_other_ready_agent_there_is_only_try_again(cx: &mut TestAppContext) {
    let harness = open(arm_whose_agent_didnt_come(), "not_installed", cx);
    assert!(!harness.is_on_screen("use-another-agent", cx));
    assert!(harness.is_on_screen("try-again", cx));
}
