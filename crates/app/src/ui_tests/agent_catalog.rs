use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::failed_arm::{ARM, failure, notify};
use super::{Harness, listed_arm, open_api_session_with, ready_agent, session, type_in_composer};
use crate::settings_page::sections::Section;
use crate::workspace::Selection;

fn agent(name: &str, state: &str, more: Value) -> Value {
    let mut agent = ready_agent(name);
    agent["state"] = json!(state);
    for (field, value) in more.as_object().cloned().unwrap_or_default() {
        agent[field] = value;
    }
    agent
}

fn listed(name: &str, group: &str, state: &str) -> Value {
    json!({
        "name": name,
        "shown_name": name,
        "group": group,
        "state": state,
        "reason": null,
        "version": "1.64.0",
        "maker": "Block",
        "license": "Apache-2.0",
        "page": "https://example.com/agent",
        "bytes": 62_000_000,
    })
}

fn with_reason(mut agent: Value, reason: &str) -> Value {
    agent["reason"] = json!(reason);
    agent
}

fn catalog(is_offline: bool) -> Value {
    json!({
        "agents": [
            listed("claude-code", "tested", "yours"),
            listed("codex", "tested", "can_install"),
            listed("amp", "more", "can_install"),
            with_reason(listed("cursor", "more", "cant_install"), "No checksum: tako can't check it"),
            listed("goose", "more", "can_install"),
            listed("kimi", "more", "can_install"),
            listed("zeroclaw", "more", "can_install"),
        ],
        "read_at": "2026-12-28T10:00:00Z",
        "is_offline": is_offline,
    })
}

fn settings_with(agents: &[Value], catalog: &Value, cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", "/w/api")]);
    settings_on(takod, agents, catalog, cx)
}

fn settings_on(
    takod: Arc<FakeTakod>,
    agents: &[Value],
    catalog: &Value,
    cx: &mut TestAppContext,
) -> Harness {
    takod.set_reply(method::AGENT_LIST, json!({"agents": agents}));
    takod.set_reply(method::AGENT_CATALOG, catalog.clone());
    let harness = Harness::start_with(cx, takod, true);
    harness.click("open-settings", cx);
    harness.click(Section::AgentsAndModels.id(), cx);
    harness
}

fn open_the_list(catalog: &Value, cx: &mut TestAppContext) -> Harness {
    let harness = settings_with(&[ready_agent("claude-code")], catalog, cx);
    harness.click("add-agent", cx);
    harness
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn changed(harness: &Harness, agent: &Value, cx: &mut TestAppContext) {
    let changed = json!({"agents": [agent]});
    notify(harness, method::AGENT_CATALOG_CHANGED, changed, cx);
}

#[gpui::test]
fn the_list_opens_from_settings_and_closes_with_escape(cx: &mut TestAppContext) {
    let harness = open_the_list(&catalog(false), cx);
    assert!(harness.is_on_screen("agent-catalog", cx));
    assert!(harness.is_on_screen("catalog-claude-code", cx));
    assert!(!harness.is_on_screen("install-claude-code", cx));
    assert!(harness.is_on_screen("page-cursor", cx));
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "escape");
    cx.run_until_parked();
    assert!(!harness.is_on_screen("agent-catalog", cx));
}

#[gpui::test]
fn the_list_shows_four_more_agents_until_you_ask_for_all(cx: &mut TestAppContext) {
    let harness = open_the_list(&catalog(false), cx);
    assert!(harness.is_on_screen("catalog-kimi", cx));
    assert!(!harness.is_on_screen("catalog-zeroclaw", cx));
    harness.click("show-all-agents", cx);
    assert!(harness.is_on_screen("catalog-zeroclaw", cx));
    assert!(!harness.is_on_screen("show-all-agents", cx));
}

#[gpui::test]
fn a_search_finds_every_agent_or_offers_your_own_file(cx: &mut TestAppContext) {
    let harness = open_the_list(&catalog(false), cx);
    type_text(&harness, "zero", cx);
    assert!(harness.is_on_screen("catalog-zeroclaw", cx));
    assert!(!harness.is_on_screen("catalog-goose", cx));
    type_text(&harness, " aider", cx);
    assert!(harness.is_on_screen("no-agent-matches", cx));
    assert!(harness.is_on_screen("add-your-own", cx));
}

#[gpui::test]
fn install_shows_how_far_it_is_and_cancel_stops_it(cx: &mut TestAppContext) {
    let harness = open_the_list(&catalog(false), cx);
    harness.click("install-goose", cx);
    assert_eq!(
        harness.takod.sent(method::AGENT_FETCH),
        [json!({"agent": "goose"})]
    );
    let progress = json!({"agent": "goose", "bytes": 31_000_000, "total_bytes": 62_000_000});
    notify(&harness, method::AGENT_FETCHING, progress, cx);
    assert!(harness.is_on_screen("install-progress", cx));
    harness.click("cancel-goose", cx);
    assert_eq!(
        harness.takod.sent(method::AGENT_STOP_FETCH),
        [json!({"agent": "goose"})]
    );
    changed(&harness, &listed("goose", "more", "can_install"), cx);
    assert!(!harness.is_on_screen("install-progress", cx));
    assert!(harness.is_on_screen("install-goose", cx));
}

#[gpui::test]
fn an_install_takod_refuses_can_be_tried_again(cx: &mut TestAppContext) {
    let harness = open_the_list(&catalog(false), cx);
    harness
        .takod
        .fail_with(method::AGENT_FETCH, RpcError::internal("No space left."));
    harness.click("install-goose", cx);
    assert!(!harness.is_on_screen("install-progress", cx));
    harness.click("install-goose", cx);
    assert_eq!(harness.calls_to(method::AGENT_FETCH), 2);
}

#[gpui::test]
fn offline_nothing_installs_and_try_again_reads_the_list(cx: &mut TestAppContext) {
    let harness = open_the_list(&catalog(true), cx);
    assert!(harness.is_on_screen("agents-offline", cx));
    harness.click("install-goose", cx);
    assert_eq!(harness.calls_to(method::AGENT_FETCH), 0);
    harness
        .takod
        .set_reply(method::AGENT_CATALOG, catalog(false));
    harness.click("read-agents-again", cx);
    assert_eq!(harness.calls_to(method::AGENT_CATALOG), 2);
    assert!(!harness.is_on_screen("agents-offline", cx));
}

#[gpui::test]
fn settings_lists_the_agents_on_this_mac(cx: &mut TestAppContext) {
    let agents = [
        agent("claude-code", "ready", json!({"copy": "yours"})),
        agent("codex", "ready", json!({"copy": "takos"})),
        agent("opencode", "not_installed", json!({})),
        agent(
            "goose",
            "ready",
            json!({"copy": "takos", "source": "installed", "update": "1.65.0"}),
        ),
    ];
    let harness = settings_with(&agents, &catalog(false), cx);
    assert!(harness.is_on_screen("agent-claude-code", cx));
    assert!(!harness.is_on_screen("remove-claude-code", cx));
    assert!(harness.is_on_screen("remove-codex", cx));
    assert!(!harness.is_on_screen("agent-opencode", cx));
    harness.click("install-goose", cx);
    assert_eq!(
        harness.takod.sent(method::AGENT_FETCH),
        [json!({"agent": "goose"})]
    );
}

#[gpui::test]
fn a_copy_that_changed_on_disk_can_be_fetched_again(cx: &mut TestAppContext) {
    let reason = json!({"reason": "codex-acp changed on disk.", "copy": "takos"});
    let changed = agent("codex", "broken", reason);
    let mut your_file = agent("mine", "broken", json!({"reason": "Line 3: no start."}));
    your_file["source"] = json!("yours");
    let harness = settings_with(&[changed, your_file], &catalog(false), cx);
    assert!(!harness.is_on_screen("install-mine", cx));
    harness.click("install-codex", cx);
    assert_eq!(
        harness.takod.sent(method::AGENT_FETCH),
        [json!({"agent": "codex"})]
    );
}

#[gpui::test]
fn remove_asks_first(cx: &mut TestAppContext) {
    let codex = agent("codex", "ready", json!({"copy": "takos"}));
    let harness = settings_with(&[codex], &catalog(false), cx);
    harness
        .takod
        .set_reply(method::AGENT_USED_BY, json!({"arms": 1}));
    harness.click("remove-codex", cx);
    harness.click("keep-codex", cx);
    assert_eq!(harness.calls_to(method::AGENT_REMOVE), 0);
    harness.click("remove-codex", cx);
    harness.click("remove-now-codex", cx);
    assert_eq!(
        harness.takod.sent(method::AGENT_REMOVE),
        [json!({"agent": "codex"})]
    );
    let gone = agent("codex", "not_installed", json!({"copy": null}));
    notify(&harness, method::AGENT_CHANGED, gone, cx);
    assert!(!harness.is_on_screen("agent-codex", cx));
}

#[gpui::test]
fn sign_in_from_settings_opens_a_terminal_in_your_last_session(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let signed_out = json!({"copy": "yours", "is_signed_out": true, "can_sign_in": true});
    let claude = agent("claude-code", "ready", signed_out);
    let harness = settings_with(&[claude], &catalog(false), cx);
    harness.click("sign-in-claude-code", cx);
    let opened = harness.takod.sent(method::TERMINAL_OPEN);
    assert_eq!(
        opened[0]["start"],
        json!({"kind": "sign_in", "agent": "claude-code"})
    );
    assert_eq!(opened[0]["session"], "api");
    assert!(matches!(harness.selection(cx), Selection::Session(_)));
}

#[gpui::test]
fn with_no_session_a_signed_out_agent_has_no_sign_in(cx: &mut TestAppContext) {
    let signed_out = json!({"copy": "yours", "is_signed_out": true, "can_sign_in": true});
    let claude = agent("claude-code", "ready", signed_out);
    let harness = settings_on(FakeTakod::new(), &[claude], &catalog(false), cx);
    assert!(harness.is_on_screen("agent-claude-code", cx));
    assert!(!harness.is_on_screen("sign-in-claude-code", cx));
}

fn new_session_with(agents: &[Value], cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_reply(method::AGENT_LIST, json!({"agents": agents}));
    takod.set_reply(method::AGENT_CATALOG, catalog(false));
    Harness::start_with(cx, takod, true)
}

fn missing(name: &str) -> Value {
    agent(name, "not_installed", json!({"copy_bytes": 381_000_000}))
}

#[gpui::test]
fn with_no_agent_you_pick_one_and_your_message_stays(cx: &mut TestAppContext) {
    let harness = new_session_with(&[missing("claude-code"), missing("codex")], cx);
    assert!(harness.is_on_screen("no-agent-yet", cx));
    assert!(harness.is_on_screen("needs-an-agent", cx));
    harness.click("install-claude-code", cx);
    assert_eq!(
        harness.takod.sent(method::AGENT_FETCH),
        [json!({"agent": "claude-code"})]
    );
    let fetching = agent("claude-code", "fetching", json!({}));
    notify(&harness, method::AGENT_CHANGED, fetching, cx);
    assert!(harness.is_on_screen("installing-an-agent", cx));
    assert!(harness.is_on_screen("installing-agent-chip", cx));
    harness.click("send-button", cx);
    assert_eq!(harness.calls_to(method::SESSION_OPEN), 0);
    let ready = agent("claude-code", "ready", json!({"copy": "takos"}));
    notify(&harness, method::AGENT_CHANGED, ready, cx);
    assert!(!harness.is_on_screen("installing-an-agent", cx));
    assert!(!harness.is_on_screen("no-agent-yet", cx));
}

#[gpui::test]
fn see_all_agents_opens_the_list(cx: &mut TestAppContext) {
    let harness = new_session_with(&[missing("claude-code")], cx);
    harness.click("see-all-agents", cx);
    assert!(harness.is_on_screen("agent-catalog", cx));
}

#[gpui::test]
fn an_agent_that_is_too_old_can_wait_for_you_or_get_takos_copy(cx: &mut TestAppContext) {
    let reason = "You have v0.162.1, and tako needs v0.178.0 or newer.";
    let old = json!({"reason": reason, "copy_bytes": 395_000_000});
    let harness = new_session_with(&[agent("codex", "too_old", old)], cx);
    assert!(harness.is_on_screen("agent-too-old", cx));
    let before = harness.calls_to(method::AGENT_LIST);
    harness.click("look-again", cx);
    assert_eq!(harness.calls_to(method::AGENT_LIST), before + 1);
    harness.click("install-codex", cx);
    assert_eq!(harness.calls_to(method::AGENT_FETCH), 1);
}

#[gpui::test]
fn an_agent_you_install_is_never_picked_before_a_tested_one(cx: &mut TestAppContext) {
    let added = agent("amp", "ready", json!({"source": "installed"}));
    let harness = open_api_session_with(vec![], vec![added, ready_agent("codex")], cx);
    type_in_composer(&harness, "Add retry.", cx);
    harness.click("send-button", cx);
    assert_eq!(harness.takod.sent(method::ARM_START)[0]["agent"], "codex");
}

fn signed_out_arm() -> Value {
    let mut arm = listed_arm(ARM, "codex", false);
    let mut failed = failure("Codex isn't signed in. Sign in with its own CLI.");
    failed["code"] = json!(code::AGENT_SIGNED_OUT);
    arm["state"] = json!("failed");
    arm["failure"] = failed;
    arm
}

fn sign_in_with_exit(harness: &Harness, exit: &Value, cx: &mut TestAppContext) {
    let terminals = json!([{
        "terminal": "1",
        "session": "api",
        "folder": "/w/api",
        "arm": null,
        "title": "Codex",
        "program": null,
        "exit": exit,
    }]);
    harness
        .takod
        .set_reply(method::TERMINAL_LIST, json!({"terminals": terminals}));
    if !exit.is_null() {
        let exited = json!({"terminal": "1", "exit": exit});
        notify(harness, method::TERMINAL_EXITED, exited, cx);
    }
    let changed = json!({"session": "api", "terminals": terminals});
    notify(harness, method::TERMINAL_CHANGED, changed, cx);
}

#[gpui::test]
fn your_message_goes_out_after_you_sign_in(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let codex = agent("codex", "ready", json!({"can_sign_in": true}));
    let harness = open_api_session_with(vec![signed_out_arm()], vec![codex], cx);
    assert!(harness.is_on_screen("sign-in-to-an-agent", cx));
    harness.click("sign-in", cx);
    let opened = harness.takod.sent(method::TERMINAL_OPEN);
    assert_eq!(
        opened[0]["start"],
        json!({"kind": "sign_in", "agent": "codex"})
    );
    sign_in_with_exit(&harness, &Value::Null, cx);
    assert_eq!(harness.calls_to(method::ARM_START_AGAIN), 0);
    sign_in_with_exit(&harness, &json!({"code": 0}), cx);
    assert_eq!(
        harness.takod.sent(method::ARM_START_AGAIN),
        [json!({"arm": ARM})]
    );
}

#[gpui::test]
fn a_sign_in_you_give_up_sends_nothing(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let codex = agent("codex", "ready", json!({"can_sign_in": true}));
    let harness = open_api_session_with(vec![signed_out_arm()], vec![codex], cx);
    harness.click("sign-in", cx);
    sign_in_with_exit(&harness, &json!({"code": 1}), cx);
    assert_eq!(harness.calls_to(method::ARM_START_AGAIN), 0);
    assert!(harness.is_on_screen("sign-in-to-an-agent", cx));
}

#[gpui::test]
fn an_agent_with_no_sign_in_command_keeps_its_own_text(cx: &mut TestAppContext) {
    let harness = open_api_session_with(vec![signed_out_arm()], vec![ready_agent("codex")], cx);
    assert!(!harness.is_on_screen("sign-in-to-an-agent", cx));
}
