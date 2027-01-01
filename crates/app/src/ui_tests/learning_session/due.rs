use tako_protocol::learning_session::DueItem;
use tako_protocol::{RpcError, method};

use super::*;
use crate::ui_tests::plan::press;

fn item(name: &str, was_too_hard: bool) -> DueItem {
    let item = json!({
        "item": {"repo": "github.com/acme/api", "name": name}, "format": "trace",
        "question": "How many times does sleep() run?", "code": "sleep(1)", "error": null,
        "has_changed": false, "asks": {"kind": "choice", "choices": ["2", "3", "4"]},
        "source": {"kind": "lines", "path": "lib/net.ts", "lines": "41-42", "commit": "3f2c1ab9"},
        "read_this": [],
    });
    DueItem {
        item: serde_json::from_value(item).unwrap(),
        was_too_hard,
    }
}

fn answers(verdict: Value) -> Value {
    json!({
        "verdict": verdict, "answer": "It sleeps after the last try too.",
        "right": {"kind": "choice", "choice": 1}, "tried": null, "diff": null,
        "comes_back": "2027-01-02",
    })
}

fn with_items(items: Vec<DueItem>, verdict: Value, cx: &mut TestAppContext) -> Harness {
    let takod = takod_at(LessonMoment::DueItems(items));
    takod.set_reply(method::PRACTICE_ANSWER, answers(verdict));
    open(takod, cx)
}

fn right() -> Value {
    json!({"kind": "right"})
}

fn ended(harness: &Harness) -> usize {
    harness.takod.sent(method::TASK_DUE).len()
}

#[gpui::test]
fn you_answer_each_item_and_then_go_on(cx: &mut TestAppContext) {
    let items = vec![item("one", false), item("two", false)];
    let harness = with_items(items, right(), cx);
    assert!(harness.is_on_screen("step-Review-Now", cx));
    assert!(harness.is_on_screen("due-item", cx));
    press(&harness, "2", cx);
    assert_eq!(harness.takod.sent(method::PRACTICE_ANSWER).len(), 1);
    assert!(harness.is_on_screen("due-next", cx));
    super::super::buttons::press(&harness, "enter", cx);
    assert!(!harness.is_on_screen("due-next", cx));
    assert_eq!(ended(&harness), 0);

    harness.click("due-skip", cx);
    assert_eq!(ended(&harness), 1);
}

#[gpui::test]
fn an_item_that_was_too_hard_asks_first_and_comes_back(cx: &mut TestAppContext) {
    let harness = with_items(vec![item("one", true)], right(), cx);
    assert!(harness.is_on_screen("due-was-too-hard", cx));
    assert!(!harness.is_on_screen("due-item", cx));
    super::super::buttons::press(&harness, "enter", cx);
    assert!(harness.is_on_screen("due-item", cx));
    press(&harness, "2", cx);
    assert!(harness.is_on_screen("due-is-back", cx));
    harness.click("due-next", cx);
    assert_eq!(ended(&harness), 1);
}

#[gpui::test]
fn not_yet_leaves_it_for_another_session(cx: &mut TestAppContext) {
    let harness = with_items(vec![item("one", true)], right(), cx);
    harness.click("due-not-yet", cx);
    assert_eq!(ended(&harness), 1);
    assert!(harness.takod.sent(method::PRACTICE_ANSWER).is_empty());
}

#[gpui::test]
fn you_can_put_an_item_aside_and_take_it_back(cx: &mut TestAppContext) {
    let harness = with_items(vec![item("one", false)], right(), cx);
    harness.click("due-too-hard", cx);
    assert!(harness.is_on_screen("due-aside", cx));
    harness.click("due-undo", cx);
    assert!(harness.is_on_screen("due-item", cx));
    assert_eq!(harness.takod.sent(method::PRACTICE_SET_ASIDE).len(), 2);
}

#[gpui::test]
fn esc_skips_the_rest_and_an_error_stays_on_the_card(cx: &mut TestAppContext) {
    let harness = with_items(vec![item("one", false), item("two", false)], right(), cx);
    let error = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::TASK_DUE, error);
    press(&harness, "escape", cx);
    assert_eq!(ended(&harness), 1);
    assert!(harness.is_on_screen("learning-trouble", cx));
    harness.takod.answer_again(method::TASK_DUE);
    harness.click("due-skip-the-rest", cx);
    assert_eq!(ended(&harness), 2);
}
