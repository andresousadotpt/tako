use tako_protocol::explain::ExplainState;
use tako_protocol::learning_session::Form;
use tako_protocol::{RpcError, method};

use super::*;
use crate::ui_tests::plan::{press, send_task};

const SENTENCE: &str = "Only the client knows that it is the same write";

fn go_to(harness: &Harness, moment: LessonMoment, cx: &mut TestAppContext) {
    send_task(harness, &sample_lesson(moment), cx);
}

fn no_space() -> RpcError {
    RpcError::internal("No space left on device.")
}

#[gpui::test]
fn no_thread_shows_before_you_guess(cx: &mut TestAppContext) {
    let takod = takod_at(LessonMoment::Reads);
    let says = json!({
        "sessionUpdate": "agent_message_chunk",
        "content": {"type": "text", "text": "The key is made once, before the loop."},
    });
    takod.set_reply(method::ARM_HISTORY, json!({"updates": [says]}));
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("who-reads", cx));
    assert!(harness.is_on_screen("step-Pretest-Now", cx));
    assert!(!harness.is_on_screen("entry-0", cx));

    go_to(&harness, LessonMoment::Asks, cx);
    assert!(!harness.is_on_screen("who-reads", cx));
    assert!(!harness.is_on_screen("entry-0", cx));

    go_to(&harness, LessonMoment::Plan(Form::ExampleFirst), cx);
    assert!(!harness.is_on_screen("pretest-card", cx));
    assert!(harness.is_on_screen("entry-0", cx));
}

#[gpui::test]
fn you_guess_with_the_keyboard(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::Asks, cx);
    assert!(harness.is_on_screen("pretest-card", cx));
    press(&harness, "2", cx);
    assert!(replies(&harness, method::TASK_PRETEST).is_empty());
    harness.click("sure-fairly", cx);
    let sent = harness.takod.sent(method::TASK_PRETEST);
    let picked = json!({
        "kind": "pick", "question": 0, "choice": 1, "confidence": "fairly_sure",
    });
    assert_eq!(sent[0]["reply"], picked);

    go_to(&harness, LessonMoment::ShowsTheAnswers, cx);
    for answer in ["pretest-answer-1", "pretest-answer-2", "pretest-answer-3"] {
        assert!(harness.is_on_screen(answer, cx), "{answer}");
    }
    super::super::buttons::press(&harness, "enter", cx);
    assert_eq!(
        replies(&harness, method::TASK_PRETEST)[1],
        json!({"kind": "go_on"})
    );
}

#[gpui::test]
fn dont_know_and_skip_are_answers(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::Asks, cx);
    press(&harness, "4", cx);
    let dont_know = json!({"kind": "dont_know", "question": 0});
    assert_eq!(replies(&harness, method::TASK_PRETEST), [dont_know]);

    let harness = lesson(LessonMoment::Asks, cx);
    harness.click("pretest-skip", cx);
    assert_eq!(
        replies(&harness, method::TASK_PRETEST),
        [json!({"kind": "skip"})]
    );
}

#[gpui::test]
fn a_guess_that_cant_be_sent_says_why(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::Asks, cx);
    harness.takod.fail_with(method::TASK_PRETEST, no_space());
    press(&harness, "4", cx);
    assert!(harness.is_on_screen("pretest-not-sent", cx));
    harness.takod.answer_again(method::TASK_PRETEST);
    press(&harness, "4", cx);
    assert!(!harness.is_on_screen("pretest-not-sent", cx));
}

#[gpui::test]
fn with_no_questions_and_with_no_part_you_go_on(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::HasNoQuestions, cx);
    assert!(harness.is_on_screen("no-questions-first", cx));
    harness.takod.fail_with(method::TASK_PRETEST, no_space());
    harness.click("learning-go-on", cx);
    assert!(harness.is_on_screen("learning-trouble", cx));
    harness.takod.answer_again(method::TASK_PRETEST);
    harness.click("learning-go-on", cx);
    let go_on = json!({"kind": "go_on"});
    assert_eq!(
        replies(&harness, method::TASK_PRETEST),
        [go_on.clone(), go_on]
    );

    go_to(&harness, LessonMoment::HasNoPart, cx);
    assert!(harness.is_on_screen("no-part-for-you", cx));
    harness.click("learning-go-on", cx);
    assert_eq!(replies(&harness, method::TASK_BLANK), [json!("go_on")]);
}

#[gpui::test]
fn you_explain_the_idea_back(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::Explain(ExplainState::Open), cx);
    assert!(harness.is_on_screen("step-Explain-Now", cx));
    assert!(harness.is_on_screen("explain-card", cx));
    type_text(&harness, SENTENCE, cx);
    press(&harness, "enter", cx);
    let check = json!({"kind": "check", "text": SENTENCE});
    assert_eq!(replies(&harness, method::TASK_EXPLAIN), [check]);

    go_to(&harness, LessonMoment::Right, cx);
    assert!(!harness.is_on_screen("explain-card", cx));
    assert!(harness.is_on_screen("explain-ended", cx));
    harness.click("learning-go-on", cx);
    assert_eq!(harness.takod.sent(method::TASK_DUE).len(), 1);
}

#[gpui::test]
fn esc_skips_the_question(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::Explain(ExplainState::Open), cx);
    press(&harness, "escape", cx);
    assert_eq!(
        replies(&harness, method::TASK_EXPLAIN),
        [json!({"kind": "skip"})]
    );
}

#[gpui::test]
fn an_idea_that_wasnt_checked_can_be_checked_again(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::Explain(ExplainState::Open), cx);
    type_text(&harness, SENTENCE, cx);
    press(&harness, "enter", cx);
    let state = ExplainState::NotChecked {
        text: SENTENCE.to_string(),
        is_second: false,
    };
    go_to(&harness, LessonMoment::Explain(state), cx);
    assert!(harness.is_on_screen("explain-not-checked", cx));
    harness.click("explain-check-again", cx);
    let check = json!({"kind": "check", "text": SENTENCE});
    assert_eq!(
        replies(&harness, method::TASK_EXPLAIN),
        [check.clone(), check]
    );
}

#[gpui::test]
fn the_close_asks_what_is_still_unclear(cx: &mut TestAppContext) {
    let harness = lesson(LessonMoment::Close, cx);
    assert!(harness.is_on_screen("step-Close-Now", cx));
    harness.takod.fail_with(method::TASK_RETRO, no_space());
    harness.click("retro-field", cx);
    type_text(&harness, "Why the version goes up", cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("retro-not-saved", cx));
    harness.takod.answer_again(method::TASK_RETRO);
    harness.click("retro-again", cx);
    let line = json!({"kind": "save", "text": "Why the version goes up"});
    assert_eq!(replies(&harness, method::TASK_RETRO), [line.clone(), line]);
}
