use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::bots_page::{changed, last, open, watcher, watcher_id, with_bots};
use super::buttons::press;
use super::compare::height_of;
use super::failed_arm::notify;
use super::{Harness, listed_arm, type_in_composer};
use crate::bots_page::samples::{run, with};

const ARM: &str = "pr-watcher-1";
const STARTED: &str = "2026-12-18T11:40:00Z";
const ENDED: &str = "2026-12-18T11:52:00Z";

fn with_run(state: &str, changes: Value) -> Value {
    let run = with(run(state, STARTED), json!({"ended": ENDED}));
    with(watcher(), json!({"newest": with(run, changes)}))
}

fn said(text: &str) -> Value {
    json!({
        "sessionUpdate": "agent_message_chunk",
        "content": {"type": "text", "text": text},
    })
}

fn read_a_file(call: &str) -> Value {
    json!({
        "sessionUpdate": "tool_call", "toolCallId": call, "title": "Read ci.yml",
        "kind": "read", "status": "completed",
        "content": [{"type": "content", "content": {"type": "text", "text": "on: push"}}],
    })
}

fn has_a_thread(takod: &Arc<FakeTakod>, updates: &[Value]) {
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": format!("run-{STARTED}"), "folders": [], "repos": [], "mode": "ask",
            "model": null, "arms": [listed_arm(ARM, "claude-code", true)],
        }),
    );
    takod.set_reply(method::ARM_HISTORY, json!({"updates": updates}));
}

fn sends(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::BOT_SEND)
}

fn a_message(text: &str) -> Value {
    with(watcher_id(), json!({"text": text}))
}

fn accepts_messages(harness: &Harness) {
    let run = json!({"run": format!("run-{STARTED}")});
    harness.takod.set_reply(method::BOT_SEND, run);
}

#[gpui::test]
fn the_chat_shows_the_run_and_grows_while_the_bot_works(cx: &mut TestAppContext) {
    let takod = with_bots(vec![with_run("working", json!({"ended": null}))]);
    has_a_thread(&takod, &[read_a_file("call-1")]);
    let harness = open(takod, cx);
    assert_eq!(harness.calls_to(method::ARM_HISTORY), 1);
    assert!(harness.is_on_screen("run-started", cx));
    assert!(harness.is_on_screen("chat-row-2", cx));
    assert!(!harness.is_on_screen("chat-row-3", cx));
    let update = json!({"arm": ARM, "update": said("The test is flaky.")});
    notify(&harness, method::ARM_UPDATE, update, cx);
    assert!(harness.is_on_screen("chat-row-3", cx));
    changed(
        &harness,
        vec![with_run("done", json!({"report": "Fixed it."}))],
        cx,
    );
    assert!(harness.is_on_screen("bot-report", cx));
    assert_eq!(harness.calls_to(method::ARM_HISTORY), 1);
}

#[gpui::test]
fn a_tool_call_opens_in_the_chat(cx: &mut TestAppContext) {
    let takod = with_bots(vec![with_run("working", json!({"ended": null}))]);
    has_a_thread(&takod, &[read_a_file("call-1")]);
    let harness = open(takod, cx);
    let closed = height_of(&harness, "chat-row-2", cx);
    harness.click("fold-0", cx);
    assert!(height_of(&harness, "chat-row-2", cx) > closed);
    harness.click("fold-0", cx);
    assert_eq!(height_of(&harness, "chat-row-2", cx), closed);
}

#[gpui::test]
fn a_thread_that_takod_cant_give_says_why(cx: &mut TestAppContext) {
    let done = with_run("done", json!({"report": "Fixed it."}));
    let takod = with_bots(vec![done]);
    has_a_thread(&takod, &[]);
    takod.fail_with(method::ARM_HISTORY, RpcError::internal("no answer"));
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("cant-load-the-run", cx));
    assert!(harness.is_on_screen("bot-report", cx));
    assert_eq!(harness.calls_to(method::ARM_HISTORY), 1);
}

#[gpui::test]
fn a_click_on_a_choice_answers_a_stuck_bot(cx: &mut TestAppContext) {
    let question =
        json!({"text": "Where should I look?", "choices": ["GitHub Actions", "The log"]});
    let harness = open(
        with_bots(vec![with_run("stuck", json!({"question": question}))]),
        cx,
    );
    accepts_messages(&harness);
    assert!(harness.is_on_screen("bot-is-stuck", cx));
    harness.click("choice-1", cx);
    assert_eq!(sends(&harness), [a_message("The log")]);
    harness.click("stop-the-stuck-bot", cx);
    assert_eq!(last(&harness, method::BOT_STOP), watcher_id());
}

#[gpui::test]
fn a_bot_that_reached_its_limit_goes_on_with_a_click(cx: &mut TestAppContext) {
    let why = json!({"why": "I worked for 30 turns, and I'm not done."});
    let harness = open(with_bots(vec![with_run("stuck", why)]), cx);
    accepts_messages(&harness);
    assert!(!harness.is_on_screen("choice-0", cx));
    harness.click("go-on", cx);
    assert_eq!(sends(&harness), [a_message("Go on.")]);
}

#[gpui::test]
fn what_you_type_goes_to_the_bot_and_comes_back_when_it_cant(cx: &mut TestAppContext) {
    let harness = open(with_bots(vec![watcher()]), cx);
    harness
        .takod
        .fail_with(method::BOT_SEND, RpcError::invalid_request("It is full."));
    type_in_composer(&harness, "Look at #431 again.", cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("bot-trouble", cx));
    accepts_messages(&harness);
    harness.click("send-button", cx);
    assert!(!harness.is_on_screen("bot-trouble", cx));
    let message = a_message("Look at #431 again.");
    assert_eq!(sends(&harness), [message.clone(), message]);
    harness.click("send-button", cx);
    assert_eq!(sends(&harness).len(), 2);
}

#[gpui::test]
fn each_bot_keeps_what_you_typed_for_it(cx: &mut TestAppContext) {
    let other = crate::bots_page::samples::bot(None, "inbox-triage", "Read my email.");
    let harness = open(with_bots(vec![watcher(), other]), cx);
    accepts_messages(&harness);
    type_in_composer(&harness, "Look again.", cx);
    harness.click("bot-inbox-triage", cx);
    harness.click("send-button", cx);
    assert!(sends(&harness).is_empty());
    harness.click("bot-pr-watcher", cx);
    harness.click("send-button", cx);
    assert_eq!(sends(&harness), [a_message("Look again.")]);
}

#[gpui::test]
fn a_bot_that_is_off_takes_no_message(cx: &mut TestAppContext) {
    let harness = open(with_bots(vec![with(watcher(), json!({"on": false}))]), cx);
    accepts_messages(&harness);
    type_in_composer(&harness, "Look again.", cx);
    press(&harness, "enter", cx);
    harness.click("send-button", cx);
    assert!(sends(&harness).is_empty());
}

#[gpui::test]
fn you_allow_only_what_you_check_and_the_bot_starts_over(cx: &mut TestAppContext) {
    let refusals = json!([
        {"what": "npm publish", "allowed_by": ["run(npm publish)"]},
        {"what": "edit ci.yml", "allowed_by": ["edit(ci.yml)"]},
        {"what": "bypass", "allowed_by": []},
    ]);
    let done = with_run("done", json!({"report": "Fixed it.", "refusals": refusals}));
    let harness = open(with_bots(vec![done]), cx);
    harness.click("allow-and-run", cx);
    harness.click("blocked-2", cx);
    harness.click("allow-and-run", cx);
    assert!(harness.takod.sent(method::BOT_ALLOW_AND_RUN).is_empty());
    harness.click("blocked-0", cx);
    harness.click("blocked-1", cx);
    harness.click("blocked-0", cx);
    harness.click("allow-and-run", cx);
    assert_eq!(
        last(&harness, method::BOT_ALLOW_AND_RUN),
        json!({"run": format!("run-{STARTED}"), "what": ["edit ci.yml"]})
    );
}

#[gpui::test]
fn the_report_opens_the_pull_request(cx: &mut TestAppContext) {
    let address = "https://github.com/acme/api/pull/433";
    let work = json!({
        "folder": "/worktrees/pr-watcher", "branch": "tako/pr-watcher", "commit": null,
        "changes": null, "pull_request": address, "pull_request_ended": null,
    });
    let done = with_run("done", json!({"report": "Fixed it.", "work": work}));
    let harness = open(with_bots(vec![done]), cx);
    harness.click("open-the-pull-request", cx);
    assert_eq!(cx.opened_url().as_deref(), Some(address));
}

#[gpui::test]
fn a_run_that_failed_or_that_you_stopped_says_so(cx: &mut TestAppContext) {
    let failed = with_run("failed", json!({"why": "Claude Code stopped."}));
    let harness = open(with_bots(vec![failed]), cx);
    assert!(harness.is_on_screen("bot-failed", cx));
    changed(&harness, vec![with_run("stopped", json!({}))], cx);
    assert!(harness.is_on_screen("bot-stopped", cx));
    assert!(!harness.is_on_screen("bot-failed", cx));
}

#[gpui::test]
fn a_bot_that_changed_your_agents_settings_starts_again_when_you_say_so(cx: &mut TestAppContext) {
    let change = json!({
        "file": "/Users/example/.claude.json", "field": "/mcpServers",
        "before": "{}", "after": "{\"tracker\":\"npx\"}",
    });
    let done = with_run("done", json!({"config_changes": [change]}));
    let paused = with(done.clone(), json!({"paused": "It changed your settings."}));
    let harness = open(with_bots(vec![paused]), cx);
    assert!(harness.is_on_screen("open-the-agents-file", cx));
    harness.click("start-it-again", cx);
    assert_eq!(last(&harness, method::BOT_RUN), watcher_id());
    changed(&harness, vec![done], cx);
    assert!(!harness.is_on_screen("bot-changed-settings", cx));
}
