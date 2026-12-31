use std::sync::Arc;
use std::time::Duration;

use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::buttons::{closes_with_the_keyboard, opens_and_closes, press};
use super::{Harness, session};

const API: &str = "github.com/acme/api";
const CODE: &str = "fn backoff() {\n  return ____\n}";
const WEB: &str = "github.com/acme/web";

fn item(repo: &str, name: &str, format: &str, asks: Value) -> Value {
    json!({
        "item": {"repo": repo, "name": name}, "format": format,
        "question": "Why does a sync write need a key?", "code": null, "error": null,
        "has_changed": false, "asks": asks,
        "source": {"kind": "lines", "path": "lib/net.ts", "lines": "41-42", "commit": "3f2c1ab9"},
        "read_this": [],
    })
}

fn days() -> Value {
    json!({"forgot": "2026-12-29", "with_effort": "2027-01-02", "easily": "2027-01-11"})
}

fn flashcard(repo: &str, name: &str) -> Value {
    let asks = json!({"kind": "rating", "back": "It throws the last error.", "days": days()});
    item(repo, name, "flashcard", asks)
}

fn trace() -> Value {
    item(
        WEB,
        "trace",
        "trace",
        json!({"kind": "choice", "choices": ["1", "2", "3"]}),
    )
}

fn explain() -> Value {
    item(API, "explain", "explain", json!({"kind": "words"}))
}

fn order() -> Value {
    let lines = json!(["save()", "seen()", "remember()"]);
    item(
        API,
        "order",
        "order_lines",
        json!({"kind": "order", "lines": lines}),
    )
}

fn gap() -> Value {
    gap_with(json!("npm test"))
}

fn gap_with(command: Value) -> Value {
    let asks = json!({"kind": "gap", "command": command});
    let mut gap = item(WEB, "backoff", "coding", asks);
    gap["code"] = json!(CODE);
    gap
}

fn fill_the_gap(harness: &Harness, cx: &mut TestAppContext) {
    harness.click("practice-gap", cx);
    type_text(harness, "2 * i", cx);
    press(harness, "enter", cx);
}

fn listed(ready: &[Value]) -> Value {
    json!({"ready": ready, "next": null, "broken": []})
}

fn result(verdict: Value) -> Value {
    json!({
        "verdict": verdict, "answer": "It sleeps after the last try too.", "right": null,
        "tried": null, "diff": null, "comes_back": "2027-01-02",
    })
}

fn takod_with(ready: &[Value]) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("s1", "/Users/example/repos/api")]);
    takod.set_reply(method::PRACTICE_LIST, listed(ready));
    takod.set_reply(method::PRACTICE_ANSWER, result(json!({"kind": "rated"})));
    takod
}

fn open(ready: &[Value], cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod_with(ready), true);
    harness.click("page-practice", cx);
    harness
}

fn last(harness: &Harness, method: &str) -> Value {
    harness.takod.sent(method).pop().unwrap()
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_input(text);
    cx.run_until_parked();
}

fn ready(harness: &Harness, cx: &mut TestAppContext) -> usize {
    let window = harness.window(cx);
    window
        .update(cx, |workspace, _, cx| {
            workspace.practice_page().read(cx).ready()
        })
        .unwrap()
}

fn items_changed(harness: &Harness, ready: usize, cx: &mut TestAppContext) {
    let changed = json!({"ready": ready});
    harness
        .takod
        .notify_app(method::PRACTICE_CHANGED, Some(changed));
    cx.run_until_parked();
}

#[gpui::test]
fn the_sidebar_counts_the_ready_items_before_you_open_the_page(cx: &mut TestAppContext) {
    let takod = takod_with(&[flashcard(API, "one"), trace()]);
    let harness = Harness::start_with(cx, takod, true);
    assert_eq!(ready(&harness, cx), 2);
    assert!(harness.is_on_screen("practice-count", cx));
    items_changed(&harness, 0, cx);
    assert!(!harness.is_on_screen("practice-count", cx));
}

#[gpui::test]
fn you_flip_a_card_and_rate_it_with_the_keyboard(cx: &mut TestAppContext) {
    let harness = open(&[flashcard(API, "one"), flashcard(API, "two")], cx);
    press(&harness, "2", cx);
    assert_eq!(harness.calls_to(method::PRACTICE_ANSWER), 0);
    press(&harness, "space", cx);
    assert!(harness.is_on_screen("practice-ratings", cx));
    press(&harness, "2", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    assert_eq!(sent["item"]["name"], "one");
    assert_eq!(
        sent["reply"],
        json!({"kind": "rated", "recall": "with_effort"})
    );
    assert!(harness.is_on_screen("comes-back", cx));
    press(&harness, "space", cx);
    press(&harness, "1", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    assert_eq!(sent["item"]["name"], "two");
    assert_eq!(sent["reply"]["recall"], "forgot");
}

#[gpui::test]
fn a_choice_shows_the_right_answer_and_the_card_stays(cx: &mut TestAppContext) {
    let harness = open(&[trace()], cx);
    let mut wrong = result(json!({"kind": "wrong"}));
    wrong["right"] = json!({"kind": "choice", "choice": 2});
    harness.takod.set_reply(method::PRACTICE_ANSWER, wrong);
    harness.takod.set_reply(method::PRACTICE_LIST, listed(&[]));
    harness.click("practice-choice-2", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    assert_eq!(sent["reply"], json!({"kind": "choice", "choice": 1}));
    items_changed(&harness, 0, cx);
    assert!(harness.is_on_screen("practice-answered", cx));
    assert!(harness.is_on_screen("practice-answer", cx));
    assert!(harness.is_on_screen("comes-back", cx));
}

#[gpui::test]
fn you_rate_your_own_words_when_no_agent_is_ready(cx: &mut TestAppContext) {
    let harness = open(&[explain()], cx);
    harness.click("practice-check", cx);
    assert_eq!(harness.calls_to(method::PRACTICE_ANSWER), 0);
    let rate = json!({"kind": "rate_yourself", "days": days()});
    harness
        .takod
        .set_reply(method::PRACTICE_ANSWER, result(rate));
    harness.click("practice-words", cx);
    type_text(&harness, "So a retry 1 2 3 saves once", cx);
    press(&harness, "cmd-enter", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    let words = json!({"kind": "words", "text": "So a retry 1 2 3 saves once"});
    assert_eq!(sent["reply"], words);
    assert!(harness.is_on_screen("practice-ratings", cx));
    let rated = result(json!({"kind": "rated"}));
    harness.takod.set_reply(method::PRACTICE_ANSWER, rated);
    press(&harness, "3", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    assert_eq!(sent["reply"], json!({"kind": "rated", "recall": "easily"}));
    assert!(harness.is_on_screen("practice-words", cx));
    assert!(harness.is_on_screen("practice-answer", cx));
}

#[gpui::test]
fn you_move_a_line_with_the_keyboard(cx: &mut TestAppContext) {
    let harness = open(&[order()], cx);
    harness.click("practice-line-0", cx);
    press(&harness, "alt-down", cx);
    harness.click("practice-check", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    let lines = json!(["seen()", "save()", "remember()"]);
    assert_eq!(sent["reply"], json!({"kind": "order", "lines": lines}));
}

#[gpui::test]
fn enter_runs_only_the_command_and_the_code_that_the_card_shows(cx: &mut TestAppContext) {
    let harness = open(&[gap()], cx);
    assert!(harness.is_on_screen("practice-command", cx));
    assert!(!harness.is_on_screen("practice-check", cx));
    fill_the_gap(&harness, cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    let shown = json!({"code": CODE, "command": "npm test"});
    assert_eq!(
        sent["reply"],
        json!({"kind": "gap", "text": "2 * i", "shown": shown})
    );
}

#[gpui::test]
fn a_gap_with_no_command_to_run_only_checks(cx: &mut TestAppContext) {
    let harness = open(&[gap_with(Value::Null)], cx);
    assert!(!harness.is_on_screen("practice-command", cx));
    harness.click("practice-gap", cx);
    type_text(&harness, "2 * i", cx);
    harness.click("practice-check", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    assert_eq!(sent["reply"]["shown"]["command"], Value::Null);
}

#[gpui::test]
fn a_running_test_shows_its_command_and_stop_ends_it(cx: &mut TestAppContext) {
    let harness = open(&[gap()], cx);
    let window = harness.window(cx);
    let run = window.update(cx, |workspace, window, cx| {
        let page = workspace.practice_page().clone();
        page.update(cx, |page, cx| {
            page.do_in_a_preview("run backoff 2 * i", window, cx)
        });
    });
    run.unwrap();
    cx.run_until_parked();
    assert!(harness.is_on_screen("practice-running", cx));
    assert!(!harness.is_on_screen("practice-command", cx));
    harness.click("practice-stop", cx);
    let sent = last(&harness, method::PRACTICE_STOP_TEST);
    assert_eq!(sent["item"], json!({"repo": WEB, "name": "backoff"}));
}

#[gpui::test]
fn a_test_that_passes_or_fails_says_what_the_code_says(cx: &mut TestAppContext) {
    for (verdict, tried, box_of_it) in [
        (
            "right",
            json!({"kind": "passed", "says": "2 ** i"}),
            "practice-right",
        ),
        (
            "wrong",
            json!({"kind": "failed", "says": "2 ** i", "output": "expected 4, got 2"}),
            "practice-error",
        ),
    ] {
        let harness = open(&[gap()], cx);
        let mut answered = result(json!({"kind": verdict}));
        answered["tried"] = tried;
        harness.takod.set_reply(method::PRACTICE_ANSWER, answered);
        fill_the_gap(&harness, cx);
        assert!(harness.is_on_screen(box_of_it, cx), "{verdict}");
        assert!(harness.is_on_screen("comes-back", cx), "{verdict}");
        assert!(!harness.is_on_screen("practice-ratings", cx), "{verdict}");
    }
}

#[gpui::test]
fn an_item_that_changed_since_shows_its_card_again(cx: &mut TestAppContext) {
    let harness = open(&[gap()], cx);
    let changed = RpcError::invalid_request("the item changed, so look at it again");
    harness.takod.fail_with(method::PRACTICE_ANSWER, changed);
    let now = listed(&[gap_with(json!("npm run other"))]);
    harness.takod.set_reply(method::PRACTICE_LIST, now);
    fill_the_gap(&harness, cx);
    harness.takod.answer_again(method::PRACTICE_ANSWER);
    fill_the_gap(&harness, cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    assert_eq!(sent["reply"]["shown"]["command"], "npm run other");
}

#[gpui::test]
fn a_flag_takes_the_card_away_until_you_undo_it(cx: &mut TestAppContext) {
    let harness = open(&[flashcard(API, "one")], cx);
    harness.click("flag-one", cx);
    let sent = last(&harness, method::PRACTICE_SET_ASIDE);
    assert_eq!(sent["to"], json!({"kind": "flagged"}));
    assert!(!harness.is_on_screen("flashcard", cx));
    harness.click("undo-one", cx);
    let sent = last(&harness, method::PRACTICE_SET_ASIDE);
    assert_eq!(sent["to"], json!({"kind": "back", "has_changed": false}));
    items_changed(&harness, 1, cx);
    assert!(harness.is_on_screen("flashcard", cx));
}

#[gpui::test]
fn too_hard_waits_for_a_learning_session(cx: &mut TestAppContext) {
    let harness = open(&[flashcard(API, "one")], cx);
    harness.click("too-hard-one", cx);
    let sent = last(&harness, method::PRACTICE_SET_ASIDE);
    assert_eq!(sent["to"], json!({"kind": "too_hard"}));
    assert!(harness.is_on_screen("undo-one", cx));
}

#[gpui::test]
fn the_source_opens_over_the_card_and_escape_closes_it(cx: &mut TestAppContext) {
    let harness = open(&[flashcard(API, "one")], cx);
    harness.takod.set_reply(
        method::PRACTICE_SOURCE,
        json!({"text": "const key = 1\nsend(key)"}),
    );
    harness.click("practice-source-one", cx);
    assert!(harness.is_on_screen("practice-popover", cx));
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("practice-popover", cx));
}

#[gpui::test]
fn the_menu_shows_the_items_of_one_repo(cx: &mut TestAppContext) {
    let harness = open(&[flashcard(API, "one"), trace()], cx);
    harness.click("practice-filter", cx);
    harness.click("practice-show-web", cx);
    assert!(harness.is_on_screen("practice-trace", cx));
    assert!(!harness.is_on_screen("practice-one", cx));
}

#[gpui::test]
fn an_answer_that_isnt_saved_says_so_and_you_can_try_again(cx: &mut TestAppContext) {
    let harness = open(&[trace()], cx);
    harness.takod.fail_with(
        method::PRACTICE_ANSWER,
        RpcError::internal("the disk is full".to_string()),
    );
    harness.click("practice-choice-1", cx);
    assert!(harness.is_on_screen("practice-trouble", cx));
    assert!(harness.is_on_screen("practice-choice-1", cx));
}

#[gpui::test]
fn a_page_with_no_items_says_where_they_come_from(cx: &mut TestAppContext) {
    let harness = open(&[], cx);
    assert!(harness.is_on_screen("nothing-ready", cx));
}

#[gpui::test]
fn a_file_tako_cant_read_has_a_way_to_open_it(cx: &mut TestAppContext) {
    let takod = takod_with(&[]);
    let path = "/Users/example/repos/api/.tako/practice/why.md";
    takod.set_reply(
        method::PRACTICE_LIST,
        json!({"ready": [], "next": null, "broken": [
            {"path": path, "line": 4, "column": null, "message": "it has no value."},
        ]}),
    );
    let harness = Harness::start_with(cx, takod, true);
    harness.click("page-practice", cx);
    assert!(harness.is_on_screen("open-why.md", cx));
    assert!(!harness.is_on_screen("nothing-ready", cx));
}

#[gpui::test]
fn a_second_click_closes_each_menu(cx: &mut TestAppContext) {
    let mut with_a_page = flashcard(API, "two");
    with_a_page["read_this"] = json!([{
        "url": "https://example.com/retries", "look_for": "Why a write needs a key", "minutes": 5,
    }]);
    let harness = open(&[flashcard(API, "one"), with_a_page], cx);
    harness.takod.set_reply(
        method::PRACTICE_SOURCE,
        json!({"text": "const key = 1\nsend(key)"}),
    );
    opens_and_closes(&harness, "practice-filter", "practice-repos", cx);
    for button in [
        "practice-source-one",
        "practice-read-this-one",
        "practice-source-two",
        "practice-read-this-two",
    ] {
        opens_and_closes(&harness, button, "practice-popover", cx);
    }
}

#[gpui::test]
fn enter_or_space_on_the_filter_closes_its_menu(cx: &mut TestAppContext) {
    let harness = open(&[flashcard(API, "one")], cx);
    closes_with_the_keyboard(&harness, "practice-filter", "practice-repos", 1, cx);
}

const BODY: &str = "fn backoff() {\n  ____\n}";

fn drill_with(command: Value) -> Value {
    let asks = json!({"kind": "drill", "command": command});
    let mut drill = item(WEB, "rebuild", "drill", asks);
    drill["question"] = json!("Rebuild backoff(). It doubles the wait on each try.");
    drill["code"] = json!(BODY);
    drill
}

fn drill() -> Value {
    drill_with(json!("npm test"))
}

fn open_the_drill(ready: &[Value], cx: &mut TestAppContext) -> Harness {
    let harness = open(ready, cx);
    harness.takod.set_reply(
        method::PRACTICE_OPEN_DRILL,
        json!({
            "above": ["// Waits longer", "fn backoff() {"], "below": ["}"],
            "first_line": 6, "indent": "  ", "comes_back_late": "2026-12-30",
        }),
    );
    harness.click("open-the-editor", cx);
    harness
}

fn wait(seconds: u64, cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_secs(seconds));
    cx.run_until_parked();
}

fn answers_a_drill(harness: &Harness, verdict: Value, tried: Value) {
    let mut answered = result(verdict);
    answered["tried"] = tried;
    answered["right"] = json!({"kind": "body", "text": "  return 2 ** i"});
    harness.takod.set_reply(method::PRACTICE_ANSWER, answered);
}

#[gpui::test]
fn you_rebuild_a_function_and_the_card_says_how_it_went(cx: &mut TestAppContext) {
    let harness = open_the_drill(&[drill()], cx);
    assert!(harness.is_on_screen("drill-clock", cx));
    assert!(!harness.is_on_screen("practice-page", cx));
    type_text(&harness, "return 2 * i", cx);
    wait(48, cx);
    let passed = json!({"kind": "passed", "says": "  return 2 ** i"});
    answers_a_drill(&harness, json!({"kind": "right"}), passed);
    press(&harness, "cmd-enter", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    let shown = json!({"code": BODY, "command": "npm test"});
    assert_eq!(
        sent["reply"],
        json!({"kind": "drill", "text": "  return 2 * i", "is_late": false, "shown": shown})
    );
    assert_eq!(sent["seconds"], 48);
    assert!(harness.is_on_screen("practice-right", cx));
    assert!(harness.is_on_screen("what-the-code-says", cx));
    harness.click("back-to-practice", cx);
    assert!(harness.is_on_screen("drill-passed", cx));
    assert!(harness.is_on_screen("comes-back", cx));
    assert!(!harness.is_on_screen("open-the-editor", cx));
}

#[gpui::test]
fn a_failed_test_stops_the_clock_until_you_type(cx: &mut TestAppContext) {
    let harness = open_the_drill(&[drill()], cx);
    type_text(&harness, "return 2", cx);
    wait(10, cx);
    let failed = json!({"kind": "failed", "says": null, "output": "expected 4, got 2"});
    answers_a_drill(&harness, json!({"kind": "try_again"}), failed);
    harness.click("run-the-test", cx);
    assert!(harness.is_on_screen("practice-error", cx));
    assert!(!harness.is_on_screen("what-the-code-says", cx));
    wait(60, cx);
    press(&harness, "cmd-enter", cx);
    assert_eq!(harness.calls_to(method::PRACTICE_ANSWER), 1);
    type_text(&harness, " ** i", cx);
    assert!(!harness.is_on_screen("practice-error", cx));
    wait(5, cx);
    press(&harness, "cmd-enter", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    assert_eq!(sent["reply"]["text"], "  return 2 ** i");
    assert_eq!(sent["seconds"], 15);
}

#[gpui::test]
fn you_leave_the_editor_and_your_code_and_time_stay(cx: &mut TestAppContext) {
    let harness = open_the_drill(&[drill()], cx);
    type_text(&harness, "return 2", cx);
    wait(30, cx);
    harness.click("leave-the-drill", cx);
    assert!(harness.is_on_screen("drill-card-clock", cx));
    wait(60, cx);
    harness.click("page-repos", cx);
    harness.click("page-practice", cx);
    harness.click("open-the-editor", cx);
    assert_eq!(harness.calls_to(method::PRACTICE_OPEN_DRILL), 1);
    type_text(&harness, " ** i", cx);
    wait(300, cx);
    harness.click("run-the-test", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    assert_eq!(sent["reply"]["text"], "  return 2 ** i");
    assert_eq!(sent["reply"]["is_late"], true);
    assert_eq!(sent["seconds"], 330);
}

#[gpui::test]
fn show_the_code_ends_a_drill(cx: &mut TestAppContext) {
    let harness = open_the_drill(&[drill()], cx);
    answers_a_drill(&harness, json!({"kind": "wrong", "gap": null}), Value::Null);
    harness.click("show-the-code", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    assert_eq!(sent["reply"], json!({"kind": "show_code"}));
    assert!(harness.is_on_screen("what-the-code-says", cx));
    harness.click("back-to-practice", cx);
    assert!(harness.is_on_screen("drill-looked", cx));
}

#[gpui::test]
fn you_rate_a_drill_that_no_test_can_check(cx: &mut TestAppContext) {
    let harness = open_the_drill(&[drill_with(Value::Null)], cx);
    harness.click("run-the-test", cx);
    assert_eq!(harness.calls_to(method::PRACTICE_ANSWER), 0);
    let rate = json!({"kind": "rate_yourself", "days": days()});
    type_text(&harness, "return 2 * i", cx);
    answers_a_drill(&harness, rate, Value::Null);
    harness.click("run-the-test", cx);
    assert!(harness.is_on_screen("practice-ratings", cx));
    let rated = result(json!({"kind": "rated"}));
    harness.takod.set_reply(method::PRACTICE_ANSWER, rated);
    press(&harness, "2", cx);
    let sent = last(&harness, method::PRACTICE_ANSWER);
    let reply = json!({"kind": "rated", "recall": "with_effort"});
    assert_eq!(sent["reply"], reply);
    assert!(harness.is_on_screen("back-to-practice", cx));
    assert!(harness.is_on_screen("what-the-code-says", cx));
}

#[gpui::test]
fn a_drill_that_changed_since_shows_its_card_again(cx: &mut TestAppContext) {
    let harness = open_the_drill(&[drill()], cx);
    type_text(&harness, "return 2 * i", cx);
    let changed = RpcError::invalid_request("the item changed, so look at it again");
    harness.takod.fail_with(method::PRACTICE_ANSWER, changed);
    let now = listed(&[drill_with(json!("npm run other"))]);
    harness.takod.set_reply(method::PRACTICE_LIST, now);
    harness.click("run-the-test", cx);
    assert!(harness.is_on_screen("open-the-editor", cx));
    assert!(!harness.is_on_screen("drill-clock", cx));
}

#[gpui::test]
fn a_drill_that_cant_open_says_why(cx: &mut TestAppContext) {
    let harness = open(&[drill()], cx);
    harness.takod.fail_with(
        method::PRACTICE_OPEN_DRILL,
        RpcError::invalid_request("this item is no drill"),
    );
    harness.click("open-the-editor", cx);
    assert!(harness.is_on_screen("practice-trouble", cx));
    assert!(harness.is_on_screen("open-the-editor", cx));
}
