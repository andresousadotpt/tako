use std::time::Duration;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::guess::{AnswerWith, Guess, GuessAnswer, GuessState};
use tako_protocol::task::{Confidence, Task};
use tako_protocol::{RpcError, method};
use tako_testkit::{LoopMoment, sample_loop, sample_task};

use super::compare::changed;
use super::plan::{open, open_task, press, send_task, takod_with};
use super::{Harness, listed_arm, type_in_composer};
use crate::link_state::LinkState;

const SYNC: &str = "github.com/example/sync-service";
const CLIENT: &str = "src/sync/client.ts";
const ANSWERS: [&str; 3] = [
    "Around every fetch, in one wrapper",
    "Only in push(), not in pull()",
    "In the queue worker that calls sync",
];

fn asking(mut task: Task, question: &str, answer_with: AnswerWith) -> Task {
    task.guess = Some(Guess {
        question: question.to_string(),
        answer_with,
        state: GuessState::Open,
        seconds: 0,
        arms_before: vec![ArmId("reader-1".to_string())],
        found_by: None,
    });
    task
}

fn working() -> Task {
    sample_loop(LoopMoment::Running)
}

fn pick_one() -> Task {
    let choices = ANSWERS.map(str::to_string).to_vec();
    let question = "Where will the retry go?";
    asking(working(), question, AnswerWith::Choice { choices })
}

fn files() -> Task {
    asking(working(), "Which files will this touch?", AnswerWith::Files)
}

fn arms() -> Vec<Value> {
    vec![listed_arm("writer-1", "claude-code", true)]
}

fn open_files(cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(&files(), arms());
    takod.set_reply(
        method::FILE_FIND,
        json!({
            "files": [
                {"folder": "/w/sync-service", "path": CLIENT, "repo": SYNC},
                {"folder": "/w/sync-service", "path": "src/lib/net.ts", "repo": SYNC},
            ],
            "failed": [],
            "cut_short": [],
        }),
    );
    open(takod, cx)
}

fn replies(harness: &Harness) -> Vec<Value> {
    let sent = harness.takod.sent(method::TASK_ANSWER);
    sent.into_iter()
        .map(|params| params["reply"].clone())
        .collect()
}

fn wait(seconds: u32, cx: &mut TestAppContext) {
    for _ in 0..seconds {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
}

fn with_state(mut task: Task, state: GuessState) -> Task {
    if let Some(guess) = &mut task.guess {
        guess.state = state;
    }
    task
}

#[gpui::test]
fn a_key_picks_and_how_sure_sends(cx: &mut TestAppContext) {
    let harness = open_task(&pick_one(), arms(), cx);
    press(&harness, "2", cx);
    assert!(replies(&harness).is_empty());
    harness.click("sure-fairly", cx);
    assert_eq!(
        replies(&harness),
        [json!({
            "kind": "guess",
            "answer": {"kind": "choice", "choice": 1},
            "confidence": "fairly_sure",
        })]
    );
}

#[gpui::test]
fn something_else_takes_your_own_words(cx: &mut TestAppContext) {
    let harness = open_task(&pick_one(), arms(), cx);
    press(&harness, "4", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "In 2 places");
    cx.run_until_parked();
    harness.click("sure-certain", cx);
    assert_eq!(
        replies(&harness),
        [json!({
            "kind": "guess",
            "answer": {"kind": "words", "text": "In 2 places"},
            "confidence": "certain",
        })]
    );
}

#[gpui::test]
fn you_can_type_your_own_words_at_once(cx: &mut TestAppContext) {
    let task = asking(working(), "What is the cause?", AnswerWith::Words);
    let harness = open_task(&task, arms(), cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "The cache key");
    cx.run_until_parked();
    harness.click("sure-guessing", cx);
    assert_eq!(
        replies(&harness)[0]["answer"],
        json!({"kind": "words", "text": "The cache key"})
    );
}

#[gpui::test]
fn you_pick_files_from_a_list(cx: &mut TestAppContext) {
    let harness = open_files(cx);
    harness.click("sure-guessing", cx);
    assert!(replies(&harness).is_empty());
    harness.click("guess-file-1", cx);
    harness.click("guess-file-2", cx);
    harness.click("guess-file-2", cx);
    harness.click("sure-guessing", cx);
    assert_eq!(
        replies(&harness),
        [json!({
            "kind": "guess",
            "answer": {"kind": "files", "files": [{"repo": SYNC, "path": CLIENT}]},
            "confidence": "guessing",
        })]
    );
}

#[gpui::test]
fn no_answer_in_30_seconds_is_a_gap(cx: &mut TestAppContext) {
    let harness = open_task(&pick_one(), arms(), cx);
    wait(29, cx);
    assert!(replies(&harness).is_empty());
    wait(1, cx);
    assert_eq!(replies(&harness), [json!({"kind": "dont_know"})]);
    let seconds = &harness.takod.sent(method::TASK_ANSWER)[0]["seconds"];
    assert_eq!(*seconds, json!(30));
}

#[gpui::test]
fn a_pick_gives_you_30_seconds_again(cx: &mut TestAppContext) {
    let harness = open_task(&pick_one(), arms(), cx);
    wait(20, cx);
    press(&harness, "1", cx);
    wait(29, cx);
    assert!(replies(&harness).is_empty());
}

#[gpui::test]
fn the_timer_waits_while_you_are_somewhere_else(cx: &mut TestAppContext) {
    let harness = open_task(&pick_one(), arms(), cx);
    harness.click("new-session", cx);
    assert!(!harness.is_on_screen("guess-card", cx));
    wait(60, cx);
    assert!(replies(&harness).is_empty());
    harness.click("session-retry", cx);
    assert!(harness.is_on_screen("guess-card", cx));
}

#[gpui::test]
fn what_you_picked_stays_when_takod_restarts(cx: &mut TestAppContext) {
    let harness = open_task(&pick_one(), arms(), cx);
    press(&harness, "2", cx);
    harness.takod.close();
    wait(3, cx);
    assert_eq!(harness.state(cx), LinkState::Connected);
    assert!(harness.is_on_screen("sure-fairly", cx));
}

#[gpui::test]
fn esc_says_that_you_dont_know(cx: &mut TestAppContext) {
    let harness = open_task(&pick_one(), arms(), cx);
    press(&harness, "escape", cx);
    assert_eq!(replies(&harness), [json!({"kind": "dont_know"})]);
}

#[gpui::test]
fn the_question_doesnt_take_the_focus_while_you_type(cx: &mut TestAppContext) {
    let harness = open_task(&sample_task("plan-running"), arms(), cx);
    type_in_composer(&harness, "Use a", cx);
    send_task(&harness, &pick_one(), cx);
    assert!(harness.is_on_screen("guess-card", cx));
    press(&harness, "2", cx);
    assert!(!harness.is_on_screen("sure-fairly", cx));
}

#[gpui::test]
fn a_reply_that_fails_shows_why_and_you_can_try_again(cx: &mut TestAppContext) {
    let harness = open_task(&pick_one(), arms(), cx);
    let error = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::TASK_ANSWER, error);
    press(&harness, "1", cx);
    harness.click("sure-guessing", cx);
    assert!(harness.is_on_screen("guess-not-sent", cx));
    harness.click("sure-guessing", cx);
    assert_eq!(replies(&harness).len(), 2);
}

#[gpui::test]
fn the_plan_stays_covered_until_your_guess_is_in(cx: &mut TestAppContext) {
    let harness = open_task(&pick_one(), arms(), cx);
    assert!(harness.is_on_screen("covered-steps", cx));
    let answer = GuessAnswer::Choice { choice: 1 };
    let guessed = GuessState::Guessed {
        answer,
        confidence: Confidence::FairlySure,
    };
    send_task(&harness, &with_state(pick_one(), guessed), cx);
    assert!(!harness.is_on_screen("covered-steps", cx));
    assert!(!harness.is_on_screen("guess-card", cx));
    assert!(harness.is_on_screen("your-guess", cx));
}

fn open_with_changes(cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(&pick_one(), arms());
    takod.set_reply(method::WORKTREE_WATCH, changed(CLIENT));
    open(takod, cx)
}

#[gpui::test]
fn the_diff_and_the_files_stay_covered(cx: &mut TestAppContext) {
    let harness = open_with_changes(cx);
    assert!(harness.is_on_screen("hidden-until-you-guess", cx));
    harness.click("files-tab", cx);
    assert!(harness.is_on_screen("hidden-until-you-guess", cx));
    send_task(&harness, &with_state(pick_one(), GuessState::Gap), cx);
    assert!(!harness.is_on_screen("hidden-until-you-guess", cx));
}

#[gpui::test]
fn peek_anyway_skips_the_guess(cx: &mut TestAppContext) {
    let harness = open_with_changes(cx);
    harness.click("peek-anyway", cx);
    assert_eq!(replies(&harness), [json!({"kind": "peek"})]);
}

fn coming() -> Task {
    let task = asking(working(), "", AnswerWith::Files);
    with_state(task, GuessState::Coming)
}

#[gpui::test]
fn the_result_is_covered_before_the_question_is_there(cx: &mut TestAppContext) {
    let takod = takod_with(&coming(), arms());
    takod.set_reply(method::WORKTREE_WATCH, changed(CLIENT));
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("hidden-until-you-guess", cx));
    assert!(harness.is_on_screen("covered-steps", cx));
    assert!(!harness.is_on_screen("guess-card", cx));
    send_task(&harness, &pick_one(), cx);
    assert!(harness.is_on_screen("guess-card", cx));
    press(&harness, "2", cx);
    assert!(harness.is_on_screen("sure-fairly", cx));
}

#[gpui::test]
fn you_can_peek_before_the_question_is_there(cx: &mut TestAppContext) {
    let takod = takod_with(&coming(), arms());
    takod.set_reply(method::WORKTREE_WATCH, changed(CLIENT));
    let harness = open(takod, cx);
    harness.click("peek-anyway", cx);
    assert_eq!(replies(&harness), [json!({"kind": "peek"})]);
}

fn yes_or_no() -> Task {
    let question = "Will this change the API?";
    asking(working(), question, AnswerWith::YesOrNo)
}

#[gpui::test]
fn yes_or_no_takes_one_key_and_how_sure(cx: &mut TestAppContext) {
    let harness = open_task(&yes_or_no(), arms(), cx);
    assert!(harness.is_on_screen("guess-choice-2", cx));
    assert!(!harness.is_on_screen("guess-choice-3", cx));
    press(&harness, "3", cx);
    assert!(!harness.is_on_screen("sure-fairly", cx));
    press(&harness, "2", cx);
    assert!(!harness.is_on_screen("guess-field", cx));
    harness.click("sure-fairly", cx);
    assert_eq!(
        replies(&harness),
        [json!({
            "kind": "guess",
            "answer": {"kind": "choice", "choice": 1},
            "confidence": "fairly_sure",
        })]
    );
}

#[gpui::test]
fn a_peek_that_cant_be_sent_says_why(cx: &mut TestAppContext) {
    let takod = takod_with(&coming(), arms());
    takod.set_reply(method::WORKTREE_WATCH, changed(CLIENT));
    let harness = open(takod, cx);
    assert!(!harness.is_on_screen("guess-not-sent", cx));
    let error = RpcError::internal("No space left on device.");
    harness.takod.fail_with(method::TASK_ANSWER, error);
    harness.click("peek-anyway", cx);
    assert!(harness.is_on_screen("guess-not-sent", cx));
    harness.click("peek-anyway", cx);
    assert_eq!(replies(&harness).len(), 2);
    send_task(&harness, &pick_one(), cx);
    assert!(harness.is_on_screen("guess-card", cx));
    assert!(!harness.is_on_screen("guess-not-sent", cx));
}

#[gpui::test]
fn p_peeks_too(cx: &mut TestAppContext) {
    let harness = open_with_changes(cx);
    press(&harness, "p", cx);
    assert_eq!(replies(&harness), [json!({"kind": "peek"})]);
}

#[gpui::test]
fn a_plan_you_cant_see_doesnt_start(cx: &mut TestAppContext) {
    let choices = ANSWERS.map(str::to_string).to_vec();
    let task = asking(
        sample_task("plan-waiting"),
        "Where?",
        AnswerWith::Choice { choices },
    );
    let harness = open_task(&task, Vec::new(), cx);
    press(&harness, "cmd-enter", cx);
    assert!(harness.takod.sent(method::TASK_START).is_empty());
}

#[gpui::test]
fn after_a_gap_the_card_says_that_its_fine(cx: &mut TestAppContext) {
    let harness = open_task(&with_state(pick_one(), GuessState::Gap), arms(), cx);
    assert!(harness.is_on_screen("no-guess", cx));
}

#[gpui::test]
fn after_a_peek_nothing_is_left(cx: &mut TestAppContext) {
    let harness = open_task(&with_state(pick_one(), GuessState::Peeked), arms(), cx);
    for part in ["guess-card", "your-guess", "no-guess", "covered-steps"] {
        assert!(!harness.is_on_screen(part, cx), "{part}");
    }
}
