use std::path::PathBuf;

use gpui::TestAppContext;
use jiff::Timestamp;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::ask::{ErrorAskResult, ErrorSource};
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::{
    API_FOLDER, Harness, WEB_FOLDER, api_session, listed_arm, open_api_session, ready_agent,
    session, type_in_composer,
};
use crate::labels;
use crate::workspace::Selection;

const MESSAGE: &str = "**The arm “codex-1” failed.** Please find the cause and fix it.\n\nWhat failed: the arm codex-1 in the session api, on Mon 21 Dec 2026 at 10:42\nError: The agent quit.\n\nLog (last 2 lines):\n```text\nTOKEN=[REDACTED]\nexit 9\n```\n";
const FAILED_AT: &str = "2026-12-21T09:42:00Z";
const STDERR: &str = "TOKEN=[REDACTED]\nexit 9";

fn asked_session(id: &str) -> Value {
    let mut asked = api_session(Vec::new());
    asked["session"] = json!(id);
    asked["first_message"] = json!({"text": MESSAGE, "removed": 1});
    asked
}

fn with_a_failed_arm(cx: &mut TestAppContext) -> Harness {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    harness.takod.notify_app(
        method::ARM_FAILED,
        Some(json!({"arm": "codex-1", "code": -32000, "message": "The agent quit.", "stderr": STDERR, "at": FAILED_AT})),
    );
    cx.run_until_parked();
    harness
}

fn with_a_first_message(cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![
        session("api-2", API_FOLDER),
        session("web", WEB_FOLDER),
    ]);
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod.set_reply(method::SESSION_GET, asked_session("api-2"));
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api-2", cx);
    harness
}

#[gpui::test]
fn the_first_message_has_the_whole_width(cx: &mut TestAppContext) {
    let harness = with_a_first_message(cx);
    assert!(harness.is_on_screen("message-card", cx));
    assert!(!harness.is_on_screen("side-pane", cx));
}

fn composer_text(harness: &Harness, cx: &mut TestAppContext) -> String {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap()
}

fn ask_error(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    let arm = ArmId("codex-1".to_string());
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace
                .session_view()
                .read(cx)
                .ask_error_of(&arm)
                .cloned()
        })
        .unwrap()
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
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

fn needs_a_folder() -> RpcError {
    RpcError::no_folder(&ErrorSource::File {
        path: PathBuf::from("/Users/example/.tako/settings.yaml"),
    })
}

#[gpui::test]
fn ask_an_agent_sends_the_arm_and_the_error_it_showed(cx: &mut TestAppContext) {
    let harness = with_a_failed_arm(cx);
    harness.takod.set_reply(
        method::ERROR_ASK,
        ErrorAskResult {
            session: SessionId("api-2".to_string()),
            shown: true,
            removed: 1,
        },
    );
    harness.click("ask-an-agent", cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["source"], json!({"kind": "arm", "arm": "codex-1"}));
    assert_eq!(sent[0]["shown"]["message"], "The agent quit.");
    assert_eq!(sent[0]["shown"]["output"], STDERR);
    assert_eq!(sent[0]["folder"], Value::Null);
    let at: Timestamp = sent[0]["shown"]["at"].as_str().unwrap().parse().unwrap();
    assert_eq!(at, FAILED_AT.parse().unwrap());

    harness.takod.set_sessions(vec![
        session("api", API_FOLDER),
        session("api-2", API_FOLDER),
    ]);
    harness
        .takod
        .set_reply(method::SESSION_GET, asked_session("api-2"));
    harness.takod.ask_app(
        9,
        method::APP_SHOW_SESSION,
        Some(json!({"session": "api-2"})),
    );
    cx.run_until_parked();
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId("api-2".to_string()))
    );
    assert!(harness.is_on_screen("message-card", cx));
    assert!(harness.is_on_screen("removed-note", cx));
    assert_eq!(harness.calls_to(method::ARM_START), 0);
}

#[gpui::test]
fn enter_sends_the_message_and_your_notes_as_one_prompt(cx: &mut TestAppContext) {
    let harness = with_a_first_message(cx);
    type_text(&harness, "I upgraded Node.", cx);
    assert_eq!(composer_text(&harness, cx), "I upgraded Node.");
    press_enter(&harness, cx);
    let prompt = format!("{}\n\nI upgraded Node.", MESSAGE.trim_end());
    assert_eq!(sent_prompts(&harness), [(json!("api-2"), json!(prompt))]);
    assert!(!harness.is_on_screen("message-card", cx));
    assert_eq!(composer_text(&harness, cx), "");
}

#[gpui::test]
fn with_no_notes_enter_sends_the_message_alone(cx: &mut TestAppContext) {
    let harness = with_a_first_message(cx);
    press_enter(&harness, cx);
    assert_eq!(sent_prompts(&harness), [(json!("api-2"), json!(MESSAGE))]);
}

#[gpui::test]
fn a_send_that_fails_keeps_the_message_and_your_notes(cx: &mut TestAppContext) {
    let harness = with_a_first_message(cx);
    harness.takod.fail_with(
        method::ARM_START,
        RpcError::new(code::AGENT_NOT_READY, "Claude Code needs Node."),
    );
    type_text(&harness, "I upgraded Node.", cx);
    press_enter(&harness, cx);
    assert!(harness.is_on_screen("composer-error", cx));
    assert!(harness.is_on_screen("message-card", cx));
    assert_eq!(composer_text(&harness, cx).trim_end(), "I upgraded Node.");
}

#[gpui::test]
fn the_message_and_your_notes_are_there_when_you_come_back(cx: &mut TestAppContext) {
    let harness = with_a_first_message(cx);
    type_text(&harness, "I upgraded Node.", cx);

    let mut web = api_session(Vec::new());
    web["session"] = json!("web");
    harness.takod.set_reply(method::SESSION_GET, web);
    harness.click("session-web", cx);
    assert!(!harness.is_on_screen("message-card", cx));
    assert_eq!(composer_text(&harness, cx), "");
    type_in_composer(&harness, "Fix the header.", cx);
    press_enter(&harness, cx);
    assert_eq!(
        sent_prompts(&harness),
        [(json!("web"), json!("Fix the header."))]
    );

    harness
        .takod
        .set_reply(method::SESSION_GET, asked_session("api-2"));
    harness.click("session-api-2", cx);
    assert!(harness.is_on_screen("message-card", cx));
    assert_eq!(composer_text(&harness, cx), "I upgraded Node.");
}

#[gpui::test]
fn a_session_with_no_first_message_shows_no_card(cx: &mut TestAppContext) {
    let harness = open_api_session(Vec::new(), cx);
    assert!(!harness.is_on_screen("message-card", cx));
    assert!(!harness.is_on_screen("removed-note", cx));
    harness.click("composer-input", cx);
    press_enter(&harness, cx);
    assert_eq!(sent_prompts(&harness), []);
}

#[gpui::test]
fn an_error_with_no_folder_opens_the_folder_picker(cx: &mut TestAppContext) {
    let harness = with_a_failed_arm(cx);
    harness.takod.fail_with(method::ERROR_ASK, needs_a_folder());
    harness.click("ask-an-agent", cx);
    harness.takod.set_reply(
        method::ERROR_ASK,
        json!({"session": "web", "shown": true, "removed": 0}),
    );
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![PathBuf::from(WEB_FOLDER)])
    });
    cx.run_until_parked();
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1]["folder"], WEB_FOLDER);
    assert_eq!(sent[1]["source"], sent[0]["source"]);
    assert_eq!(sent[1]["shown"], sent[0]["shown"]);
    assert_eq!(ask_error(&harness, cx), None);
}

#[gpui::test]
fn a_canceled_folder_pick_asks_nothing_and_the_button_still_works(cx: &mut TestAppContext) {
    let harness = with_a_failed_arm(cx);
    harness.takod.fail_with(method::ERROR_ASK, needs_a_folder());
    harness.click("ask-an-agent", cx);
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::ERROR_ASK), 1);
    assert_eq!(ask_error(&harness, cx), None);
    harness.click("ask-an-agent", cx);
    assert_eq!(harness.calls_to(method::ERROR_ASK), 2);
}

#[gpui::test]
fn an_error_that_is_gone_says_so_under_the_error_line(cx: &mut TestAppContext) {
    let harness = with_a_failed_arm(cx);
    harness
        .takod
        .fail_with(method::ERROR_ASK, RpcError::not_found("arm", "codex-1"));
    harness.click("ask-an-agent", cx);
    assert!(harness.is_on_screen("ask-error", cx));
    assert_eq!(ask_error(&harness, cx).as_deref(), Some(labels::ERROR_GONE));
}

#[gpui::test]
fn another_error_shows_its_message_under_the_error_line(cx: &mut TestAppContext) {
    let harness = with_a_failed_arm(cx);
    harness.takod.fail_with(
        method::ERROR_ASK,
        RpcError::new(code::BAD_FOLDER, "The folder is gone."),
    );
    harness.click("ask-an-agent", cx);
    assert!(harness.is_on_screen("ask-error", cx));
    let error = ask_error(&harness, cx).unwrap();
    assert!(error.contains("The folder is gone."), "{error}");
}

#[gpui::test]
fn the_button_does_nothing_while_the_link_is_down(cx: &mut TestAppContext) {
    let harness = with_a_failed_arm(cx);
    harness.set_reachable(false);
    harness.takod.close();
    cx.run_until_parked();
    if harness.is_on_screen("ask-an-agent", cx) {
        harness.click("ask-an-agent", cx);
    }
    assert_eq!(harness.calls_to(method::ERROR_ASK), 0);
}
