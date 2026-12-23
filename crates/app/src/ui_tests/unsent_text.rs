use std::sync::Arc;

use gpui::{Keystroke, TestAppContext};
use serde_json::{Value, json};
use tako_protocol::method;
use tako_protocol::trust::TrustState;
use tako_protocol::types::SessionId;
use tako_testkit::FakeTakod;

use super::trust::{notify_trust, trust_report};
use super::{API_FOLDER, Harness, WEB_FOLDER, ready_agent, session, type_in_composer};
use crate::workspace::Selection;

fn empty_session(id: &str, folder: &str) -> Value {
    json!({
        "session": id,
        "folders": [folder],
        "repos": [],
        "mode": "ask",
        "model": null,
        "arms": [],
    })
}

fn fake_takod() -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER), session("web", WEB_FOLDER)]);
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod
}

fn open_api(harness: &Harness, cx: &mut TestAppContext) {
    harness
        .takod
        .set_reply(method::SESSION_GET, empty_session("api", API_FOLDER));
    harness.click("session-api", cx);
}

fn open_web(harness: &Harness, cx: &mut TestAppContext) {
    harness
        .takod
        .set_reply(method::SESSION_GET, empty_session("web", WEB_FOLDER));
    harness.click("session-web", cx);
}

fn composer_text(harness: &Harness, cx: &mut TestAppContext) -> String {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap()
}

fn press_enter(harness: &Harness, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "enter");
    cx.run_until_parked();
}

fn sent_prompts(harness: &Harness) -> Vec<(Value, Value)> {
    harness
        .takod
        .sent(method::ARM_START)
        .into_iter()
        .map(|params| (params["session"].clone(), params["prompt"].clone()))
        .collect()
}

#[gpui::test]
fn each_session_keeps_its_unsent_text(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, fake_takod(), true);
    open_api(&harness, cx);
    type_in_composer(&harness, "Add retry.", cx);

    open_web(&harness, cx);
    assert_eq!(composer_text(&harness, cx), "");
    type_in_composer(&harness, "Fix the header.", cx);

    open_api(&harness, cx);
    assert_eq!(composer_text(&harness, cx), "Add retry.");
    open_web(&harness, cx);
    assert_eq!(composer_text(&harness, cx), "Fix the header.");
}

#[gpui::test]
fn enter_doesnt_send_the_last_sessions_text(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, fake_takod(), true);
    open_api(&harness, cx);
    type_in_composer(&harness, "Add retry.", cx);
    open_web(&harness, cx);
    harness.click("composer-input", cx);
    press_enter(&harness, cx);
    assert_eq!(sent_prompts(&harness), []);
}

#[gpui::test]
fn sending_clears_only_that_sessions_text(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, fake_takod(), true);
    open_api(&harness, cx);
    type_in_composer(&harness, "Add retry.", cx);
    open_web(&harness, cx);
    type_in_composer(&harness, "Fix the header.", cx);
    press_enter(&harness, cx);
    assert_eq!(
        sent_prompts(&harness),
        [(json!("web"), json!("Fix the header."))]
    );
    assert_eq!(composer_text(&harness, cx), "");

    open_api(&harness, cx);
    assert_eq!(composer_text(&harness, cx), "Add retry.");
    open_web(&harness, cx);
    assert_eq!(composer_text(&harness, cx), "");
}

#[gpui::test]
fn a_reply_after_you_leave_the_session_clears_only_its_text(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, fake_takod(), true);
    open_web(&harness, cx);
    type_in_composer(&harness, "Fix the header.", cx);
    open_api(&harness, cx);
    type_in_composer(&harness, "Add retry.", cx);

    let window = harness.window(cx);
    cx.dispatch_keystroke(window.into(), Keystroke::parse("enter").unwrap());
    window
        .update(cx, |workspace, _, cx| {
            workspace.select(Selection::Session(SessionId("web".to_string())), cx)
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(
        sent_prompts(&harness),
        [(json!("api"), json!("Add retry."))]
    );
    assert_eq!(composer_text(&harness, cx), "Fix the header.");

    open_api(&harness, cx);
    assert_eq!(composer_text(&harness, cx), "");
}

#[gpui::test]
fn a_session_behind_the_trust_prompt_gets_no_text_from_the_last_one(cx: &mut TestAppContext) {
    let takod = fake_takod();
    takod.set_repo_trust_report(trust_report(TrustState::Untrusted));
    let harness = Harness::start_with(cx, takod, true);
    open_web(&harness, cx);
    type_in_composer(&harness, "Fix the header.", cx);
    notify_trust(
        &harness,
        method::REPO_TRUST_ASKED,
        TrustState::Untrusted,
        cx,
    );

    open_api(&harness, cx);
    assert!(!harness.is_on_screen("composer", cx));
    open_web(&harness, cx);
    assert_eq!(composer_text(&harness, cx), "Fix the header.");

    open_api(&harness, cx);
    notify_trust(
        &harness,
        method::REPO_TRUST_CHANGED,
        TrustState::Trusted,
        cx,
    );
    assert_eq!(composer_text(&harness, cx), "");
}
