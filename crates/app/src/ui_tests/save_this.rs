use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::{RpcError, code, method};

use super::plan::press;
use super::{Harness, listed_arm, open_api_session, type_in_composer};
use crate::pages::Page;
use crate::workspace::Selection;

const NO_ANSWER: &str = "There's no answer to save yet.";

fn saved() -> Value {
    json!({
        "note": "2026-12-29-keys", "path": "/Users/example/.tako/notes/2026-12-29-keys.md",
        "title": "The key stays the same", "first_words": "", "by": "tako", "name": "Writer",
        "repo": null, "code": [], "concepts": [], "session": "api",
        "changed_at": "2026-12-29T10:00:00Z", "error": null,
    })
}

fn say(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    type_in_composer(harness, text, cx);
    press(harness, "enter", cx);
}

fn type_more(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn with_one_arm(cx: &mut TestAppContext) -> Harness {
    open_api_session(vec![listed_arm("claude-code-1", "claude-code", false)], cx)
}

fn composer_text(harness: &Harness, cx: &mut TestAppContext) -> String {
    let window = harness.window(cx);
    window
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap()
}

#[gpui::test]
fn save_this_keeps_the_answer_and_prompts_nobody(cx: &mut TestAppContext) {
    let harness = with_one_arm(cx);
    harness.takod.set_reply(method::NOTE_SAVE_ANSWER, saved());
    say(&harness, "Save this.", cx);
    let asked = json!({"session": "api", "arm": "claude-code-1"});
    assert_eq!(harness.takod.sent(method::NOTE_SAVE_ANSWER), [asked]);
    assert!(harness.takod.sent(method::ARM_PROMPT).is_empty());
    assert!(harness.is_on_screen("saved-answer", cx));
    assert_eq!(composer_text(&harness, cx), "");

    harness.takod.set_reply(method::NOTE_GET, saved());
    harness.click("open-the-saved-note", cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Notes));
    let read = harness.takod.sent(method::NOTE_GET);
    assert_eq!(read.first(), Some(&json!({"note": "2026-12-29-keys"})));
}

#[gpui::test]
fn a_longer_message_still_goes_to_the_arm(cx: &mut TestAppContext) {
    let harness = with_one_arm(cx);
    say(&harness, "save this file", cx);
    assert!(harness.takod.sent(method::NOTE_SAVE_ANSWER).is_empty());
    assert_eq!(harness.takod.sent(method::ARM_PROMPT).len(), 1);
}

#[gpui::test]
fn with_no_answer_your_text_stays(cx: &mut TestAppContext) {
    let harness = with_one_arm(cx);
    let error = RpcError::new(code::INVALID_REQUEST, NO_ANSWER);
    harness.takod.fail_with(method::NOTE_SAVE_ANSWER, error);
    say(&harness, "save this", cx);
    assert!(harness.is_on_screen("answer-not-saved", cx));
    assert!(!harness.is_on_screen("saved-answer", cx));
    assert_eq!(composer_text(&harness, cx), "save this");
    harness.takod.set_reply(method::NOTE_SAVE_ANSWER, saved());
    press(&harness, "enter", cx);
    assert!(!harness.is_on_screen("answer-not-saved", cx));
    assert!(harness.is_on_screen("saved-answer", cx));
}

#[gpui::test]
fn with_no_arm_there_is_no_answer_yet(cx: &mut TestAppContext) {
    let harness = open_api_session(Vec::new(), cx);
    say(&harness, "save this as a note", cx);
    assert!(harness.is_on_screen("answer-not-saved", cx));
    assert!(harness.takod.sent(method::NOTE_SAVE_ANSWER).is_empty());
    assert!(harness.takod.sent(method::ARM_START).is_empty());
    assert_eq!(composer_text(&harness, cx), "save this as a note");
    type_more(&harness, ", please", cx);
    assert_eq!(composer_text(&harness, cx), "save this as a note, please");
}
