use std::time::Duration;

use serde_json::to_value;
use tako_protocol::{RpcError, method};

use super::*;
use crate::ui_tests::plan::press;
use crate::ui_tests::{API_FOLDER, api_session, ready_agent, type_in_composer};

const SYNC: &str = "github.com/example/sync-service";

fn topic(name: &str, files: &[&str]) -> Value {
    json!({"name": name, "repo": SYNC, "files": files, "concepts": []})
}

fn rows() -> Value {
    json!({"rows": [
        {
            "topic": topic("Why does the version number go up before the send?", &["lib/net.ts"]),
            "why": {"kind": "still_unclear", "note": "2026-12-29-version", "at": "2026-12-29T10:00:00Z"},
        },
        {
            "topic": topic("How the retry sends a key", &["lib/net.ts"]),
            "why": {"kind": "just_shipped", "at": "2026-12-31T10:00:00Z"},
        },
        {
            "topic": topic("lib/vector/clock.ts", &["lib/vector/clock.ts"]),
            "why": {"kind": "black_box", "times": 6},
        },
    ]})
}

fn takod(suggested: Value) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(method::SESSION_GET, api_session(Vec::new()));
    let agents = json!({"agents": [ready_agent("claude-code")]});
    takod.set_reply(method::AGENT_LIST, agents);
    takod.set_reply(method::ARM_HISTORY, json!({"updates": []}));
    takod.set_reply(method::LEARNING_SUGGEST, suggested);
    takod
}

fn the_pick(suggested: Value, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod(suggested), true);
    harness.click("session-api", cx);
    type_in_composer(&harness, "/learning", cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("pick-a-topic", cx));
    assert!(harness.takod.sent(method::ARM_START).is_empty());
    harness
}

fn learned(harness: &Harness) -> Value {
    let started = harness.takod.sent(method::ARM_START);
    assert_eq!(started.len(), 1);
    started[0]["learn"].clone()
}

#[gpui::test]
fn learning_with_no_words_asks_what_to_learn(cx: &mut TestAppContext) {
    let harness = the_pick(rows(), cx);
    for row in ["topic-1", "topic-2", "topic-3", "name-a-topic"] {
        assert!(harness.is_on_screen(row, cx), "{row}");
    }
    assert!(!harness.is_on_screen("with-no-repo", cx));
    press(&harness, "enter", cx);
    let learn = learned(&harness);
    assert_eq!(learn["minutes"], 25);
    assert_eq!(learn["why"]["kind"], "still_unclear");
    assert!(!harness.is_on_screen("pick-a-topic", cx));
}

#[gpui::test]
fn a_number_picks_a_row_and_you_choose_the_time(cx: &mut TestAppContext) {
    let harness = the_pick(rows(), cx);
    press(&harness, "2", cx);
    harness.click("minutes-50", cx);
    harness.click("start-to-learn", cx);
    let learn = learned(&harness);
    assert_eq!(learn["topic"]["name"], "How the retry sends a key");
    assert_eq!(learn["topic"]["files"], json!(["lib/net.ts"]));
    assert_eq!(learn["minutes"], 50);
}

#[gpui::test]
fn what_you_type_is_the_topic(cx: &mut TestAppContext) {
    let harness = the_pick(rows(), cx);
    harness.click("name-a-topic", cx);
    type_text(&harness, "12 factor apps", cx);
    press(&harness, "enter", cx);
    let learn = learned(&harness);
    let name_only = json!({"name": "12 factor apps", "repo": null});
    assert_eq!(learn["topic"], name_only);
    assert_eq!(learn["why"], Value::Null);
}

#[gpui::test]
fn the_name_of_a_folder_shows_what_is_inside(cx: &mut TestAppContext) {
    let harness = the_pick(rows(), cx);
    let inside = json!({"rows": [rows()["rows"][2].clone()]});
    harness.takod.set_reply(method::LEARNING_SUGGEST, inside);
    harness.click("name-a-topic", cx);
    type_text(&harness, "lib/vector", cx);
    cx.executor().advance_clock(Duration::from_millis(250));
    cx.run_until_parked();
    let asked = harness.takod.sent(method::LEARNING_SUGGEST);
    assert_eq!(asked.last().unwrap()["path"], "lib/vector");
    assert!(harness.is_on_screen("topic-1", cx));
    assert!(!harness.is_on_screen("topic-2", cx));
    harness.click("topic-1", cx);
    press(&harness, "enter", cx);
    assert_eq!(learned(&harness)["topic"]["name"], "lib/vector/clock.ts");
}

#[gpui::test]
fn with_nothing_to_suggest_you_name_a_topic(cx: &mut TestAppContext) {
    let harness = the_pick(json!({"rows": []}), cx);
    assert!(!harness.is_on_screen("topic-1", cx));
    harness.click("start-to-learn", cx);
    assert!(harness.takod.sent(method::ARM_START).is_empty());
    harness.click("name-a-topic", cx);
    type_text(&harness, "retries", cx);
    harness.click("start-to-learn", cx);
    assert_eq!(learned(&harness)["topic"]["name"], "retries");
}

#[gpui::test]
fn you_can_take_your_last_line_away(cx: &mut TestAppContext) {
    let harness = the_pick(rows(), cx);
    let left = json!({"rows": rows()["rows"].as_array().unwrap()[1..]});
    harness.takod.set_reply(method::LEARNING_SUGGEST, left);
    harness.click("dismiss-your-last-line", cx);
    let dismissed = harness.takod.sent(method::LEARNING_DISMISS);
    assert_eq!(dismissed, [json!({"note": "2026-12-29-version"})]);
    assert!(!harness.is_on_screen("dismiss-your-last-line", cx));
    assert!(!harness.is_on_screen("topic-3", cx));
}

#[gpui::test]
fn a_session_that_cant_start_keeps_the_pick_open(cx: &mut TestAppContext) {
    let harness = the_pick(rows(), cx);
    let error = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::ARM_START, error);
    press(&harness, "3", cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("learning-trouble", cx));
    harness.takod.answer_again(method::ARM_START);
    press(&harness, "enter", cx);
    assert!(!harness.is_on_screen("pick-a-topic", cx));
    assert_eq!(harness.takod.sent(method::ARM_START).len(), 2);
}

#[gpui::test]
fn esc_goes_back_to_the_composer(cx: &mut TestAppContext) {
    let harness = the_pick(rows(), cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("pick-a-topic", cx));
    assert!(harness.is_on_screen("new-arm-state", cx));
    assert!(harness.takod.sent(method::ARM_START).is_empty());
}

#[gpui::test]
fn another_topic_replaces_a_loop_that_waits_for_go(cx: &mut TestAppContext) {
    let form = tako_protocol::learning_session::Form::ExampleFirst;
    let takod = takod_at(LessonMoment::Plan(form));
    takod.set_reply(method::LEARNING_SUGGEST, rows());
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("plan-to-learn", cx));
    assert!(!harness.is_on_screen("plan-card", cx));
    harness.click("pick-another", cx);
    press(&harness, "2", cx);
    press(&harness, "enter", cx);
    assert_eq!(
        learned(&harness)["topic"]["name"],
        "How the retry sends a key"
    );
}

#[gpui::test]
fn with_no_source_you_pick_another_topic(cx: &mut TestAppContext) {
    let takod = takod_at(LessonMoment::HasNoSource);
    takod.set_reply(method::LEARNING_SUGGEST, rows());
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("no-source", cx));
    assert!(harness.is_on_screen("step-Pick-Now", cx));
    harness.click("pick-another", cx);
    assert!(harness.is_on_screen("pick-a-topic", cx));
}

#[gpui::test]
fn the_end_starts_a_new_session(cx: &mut TestAppContext) {
    let takod = takod_at(LessonMoment::Done);
    takod.set_reply(method::LEARNING_SUGGEST, rows());
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("learning-is-done", cx));
    assert!(harness.is_on_screen("step-Close-Done", cx));
    harness.click("new-learning-session", cx);
    assert!(harness.is_on_screen("pick-a-topic", cx));
}

#[gpui::test]
fn the_plan_starts_with_go(cx: &mut TestAppContext) {
    let form = tako_protocol::learning_session::Form::TryFirst;
    let harness = lesson(LessonMoment::Plan(form), cx);
    assert!(harness.is_on_screen("step-Do it-Now", cx));
    harness.click("go", cx);
    let sent = harness.takod.sent(method::TASK_START);
    assert_eq!(sent.len(), 1);
    let task = to_value(sample_lesson(LessonMoment::Plan(form)).task).unwrap();
    assert_eq!(sent[0]["task"], task);
}
