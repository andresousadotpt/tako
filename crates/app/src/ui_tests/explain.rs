use std::time::Duration;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::explain::ExplainState;
use tako_protocol::task::Task;
use tako_protocol::{RpcError, method};
use tako_testkit::{SENTENCE, one_gap, sample_explain, sample_reasons};

use super::plan::{open_task, press, send_task};
use super::pull_requests::open_with_prs;
use super::{Harness, listed_arm};

fn arms() -> Vec<Value> {
    vec![listed_arm("writer-1", "claude-code", false)]
}

fn right() -> ExplainState {
    ExplainState::Right {
        why: "The key makes a second login do nothing.".to_string(),
        at: None,
    }
}

fn shown(state: ExplainState, cx: &mut TestAppContext) -> Harness {
    open_task(&sample_explain(state), arms(), cx)
}

fn replies(harness: &Harness) -> Vec<Value> {
    let sent = harness.takod.sent(method::TASK_EXPLAIN);
    sent.into_iter()
        .map(|params| params["reply"].clone())
        .collect()
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

#[gpui::test]
fn open_pr_asks_for_one_sentence_first(cx: &mut TestAppContext) {
    let harness = open_with_prs(cx);
    send_task(&harness, &sample_explain(ExplainState::Ready), cx);
    assert!(!harness.is_on_screen("explain-card", cx));
    harness.click("open-prs", cx);
    assert_eq!(replies(&harness), [json!({"kind": "ask"})]);
    assert!(!harness.is_on_screen("push-card", cx));

    send_task(&harness, &sample_explain(ExplainState::Open), cx);
    type_text(&harness, SENTENCE, cx);
    press(&harness, "enter", cx);
    let check = json!({"kind": "check", "text": SENTENCE});
    assert_eq!(replies(&harness)[1], check);

    send_task(&harness, &sample_explain(right()), cx);
    assert!(!harness.is_on_screen("explain-card", cx));
    assert!(harness.is_on_screen("explain-ended", cx));
    assert!(harness.is_on_screen("push-card", cx));
}

#[gpui::test]
fn a_question_that_cant_open_never_stops_the_pr(cx: &mut TestAppContext) {
    let harness = open_with_prs(cx);
    send_task(&harness, &sample_explain(ExplainState::Ready), cx);
    let error = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::TASK_EXPLAIN, error);
    harness.click("open-prs", cx);
    assert!(harness.is_on_screen("push-card", cx));
}

#[gpui::test]
fn with_no_question_the_pr_opens_at_once(cx: &mut TestAppContext) {
    let harness = open_with_prs(cx);
    let task = Task {
        explain: None,
        ..sample_explain(ExplainState::Ready)
    };
    send_task(&harness, &task, cx);
    harness.click("open-prs", cx);
    assert!(harness.is_on_screen("push-card", cx));
    assert!(replies(&harness).is_empty());
}

#[gpui::test]
fn one_gap_lets_you_try_once_more_or_go_on(cx: &mut TestAppContext) {
    let harness = shown(one_gap(true), cx);
    assert!(harness.is_on_screen("explain-gap", cx));
    assert!(harness.is_on_screen("explain-line", cx));
    assert!(!harness.is_on_screen("explain-field", cx));
    harness.click("explain-again", cx);
    assert!(harness.is_on_screen("explain-field", cx));
    type_text(&harness, ", and the server saves the key", cx);
    harness.click("explain-check", cx);
    let text = format!("{SENTENCE}, and the server saves the key");
    assert_eq!(replies(&harness), [json!({"kind": "check", "text": text})]);

    send_task(&harness, &sample_explain(one_gap(false)), cx);
    assert!(!harness.is_on_screen("explain-again", cx));
    harness.click("explain-skip", cx);
    assert_eq!(replies(&harness)[1], json!({"kind": "skip"}));
}

#[gpui::test]
fn an_empty_sentence_isnt_sent(cx: &mut TestAppContext) {
    let harness = shown(ExplainState::Open, cx);
    harness.click("explain-check", cx);
    assert!(replies(&harness).is_empty());
}

#[gpui::test]
fn a_sentence_that_cant_be_sent_stays(cx: &mut TestAppContext) {
    let harness = shown(ExplainState::Open, cx);
    let error = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::TASK_EXPLAIN, error);
    type_text(&harness, SENTENCE, cx);
    harness.click("explain-check", cx);
    assert!(harness.is_on_screen("explain-not-sent", cx));
    harness.click("explain-check", cx);
    assert_eq!(replies(&harness)[0], replies(&harness)[1]);
}

#[gpui::test]
fn you_can_skip_while_the_coach_checks(cx: &mut TestAppContext) {
    let checking = ExplainState::Checking {
        text: SENTENCE.to_string(),
        is_second: false,
    };
    let harness = shown(checking, cx);
    assert!(harness.is_on_screen("explain-sent", cx));
    harness.click("explain-skip", cx);
    assert_eq!(replies(&harness), [json!({"kind": "skip"})]);
}

#[gpui::test]
fn only_the_time_in_front_of_you_counts(cx: &mut TestAppContext) {
    let harness = shown(ExplainState::Open, cx);
    for _ in 0..3 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
    harness.click("new-session", cx);
    cx.executor().advance_clock(Duration::from_secs(60));
    harness.click("session-retry", cx);
    harness.click("explain-skip", cx);
    let seconds = &harness.takod.sent(method::TASK_EXPLAIN)[0]["seconds"];
    assert!(seconds.as_u64().unwrap() <= 5, "{seconds}");
}

fn to_pick_from(state: ExplainState, cx: &mut TestAppContext) -> Harness {
    open_task(&sample_reasons(state), arms(), cx)
}

#[gpui::test]
fn a_key_picks_one_of_three_reasons(cx: &mut TestAppContext) {
    let harness = to_pick_from(ExplainState::Open, cx);
    for part in ["explain-reason-1", "explain-reason-3", "explain-skip"] {
        assert!(harness.is_on_screen(part, cx), "{part}");
    }
    assert!(!harness.is_on_screen("explain-field", cx));
    assert!(!harness.is_on_screen("explain-check", cx));
    press(&harness, "2", cx);
    assert_eq!(replies(&harness), [json!({"kind": "pick", "choice": 1})]);
}

#[gpui::test]
fn a_click_picks_a_reason_too(cx: &mut TestAppContext) {
    let harness = to_pick_from(ExplainState::Open, cx);
    harness.click("explain-reason-3", cx);
    assert_eq!(replies(&harness), [json!({"kind": "pick", "choice": 2})]);
}

#[gpui::test]
fn not_that_one_says_what_it_misses_and_lets_you_go_on(cx: &mut TestAppContext) {
    let harness = to_pick_from(one_gap(false), cx);
    for part in ["explain-reason-1", "explain-gap", "explain-line"] {
        assert!(harness.is_on_screen(part, cx), "{part}");
    }
    assert!(!harness.is_on_screen("explain-again", cx));
    assert!(!harness.is_on_screen("explain-sent", cx));
    harness.click("explain-reason-2", cx);
    assert!(replies(&harness).is_empty());
    harness.click("explain-skip", cx);
    assert_eq!(replies(&harness), [json!({"kind": "skip"})]);
}

#[gpui::test]
fn after_a_wrong_pick_only_go_on_is_left_even_when_it_cant_be_sent(cx: &mut TestAppContext) {
    let harness = to_pick_from(one_gap(false), cx);
    let error = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::TASK_EXPLAIN, error);
    harness.click("explain-skip", cx);
    assert!(harness.is_on_screen("explain-not-sent", cx));
    assert!(!harness.is_on_screen("explain-check", cx));
    harness.click("explain-skip", cx);
    assert_eq!(replies(&harness).len(), 2);
}

#[gpui::test]
fn a_pick_that_cant_be_sent_says_why(cx: &mut TestAppContext) {
    let harness = to_pick_from(ExplainState::Open, cx);
    let error = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::TASK_EXPLAIN, error);
    harness.click("explain-reason-1", cx);
    assert!(harness.is_on_screen("explain-not-sent", cx));
    harness.click("explain-reason-1", cx);
    assert_eq!(replies(&harness).len(), 2);
}

#[gpui::test]
fn the_time_shows_when_the_question_is_over(cx: &mut TestAppContext) {
    let harness = shown(ExplainState::Open, cx);
    assert!(!harness.is_on_screen("learning-took", cx));
    let owed = ExplainState::Owed { text: None };
    send_task(&harness, &sample_explain(owed), cx);
    assert!(harness.is_on_screen("learning-took", cx));
}
