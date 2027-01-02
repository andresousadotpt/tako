use std::sync::Arc;
use std::time::Duration;

use futures::{FutureExt, StreamExt};
use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::guess::{AnswerWith, Guess, GuessState};
use tako_protocol::task::Task;
use tako_protocol::{RpcError, code, method};
use tako_testkit::{FakeTakod, sample_task};

use super::buttons::press;
use super::plan::send_task;
use super::voiceover::{has_the_focus, tree, turn_on};
use super::{
    Harness, ask, asked_to_run, claude_options, close, listed_arm, ready_agent, session,
    type_in_composer,
};

const RETRY: &str = "retry";
const OTHER: &str = "other";
const ARM: &str = "writer-1";
const API: &str = "github.com/acme/api";

pub(super) fn choice_item(name: &str) -> Value {
    json!({"item": {
        "item": {"repo": API, "name": name}, "format": "trace",
        "question": "How many times does sleep() run?", "code": "sleep(1)", "error": null,
        "has_changed": false, "asks": {"kind": "choice", "choices": ["2", "3", "4"]},
        "source": {"kind": "lines", "path": "lib/net.ts", "lines": "41-42", "commit": "3f2c1ab9"},
        "read_this": [],
    }})
}

fn flashcard() -> Value {
    let days = json!({"forgot": "2026-12-29", "with_effort": "2027-01-02", "easily": "2027-01-11"});
    let mut card = choice_item("card");
    card["item"]["format"] = json!("flashcard");
    card["item"]["asks"] = json!({"kind": "rating", "back": "It throws.", "days": days});
    card
}

fn result(verdict: Value) -> Value {
    json!({
        "verdict": verdict, "answer": "It sleeps after the last try too.\nMore.",
        "right": {"kind": "choice", "choice": 1}, "tried": null, "diff": null,
        "comes_back": "2027-01-02",
    })
}

fn right() -> Value {
    result(json!({"kind": "right"}))
}

fn wrong() -> Value {
    result(json!({"kind": "wrong", "gap": null}))
}

fn session_info(id: &str, in_turn: bool, task: Option<&Task>) -> Value {
    json!({
        "session": id, "folders": ["/w/api"], "repos": [], "mode": "ask", "model": null,
        "arms": [listed_arm(ARM, "claude-code", in_turn)], "task": task,
    })
}

fn takod(in_turn: bool) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session(RETRY, "/w/api"), session(OTHER, "/w/other")]);
    takod.set_reply(method::SESSION_GET, session_info(RETRY, in_turn, None));
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod.set_reply(method::ARM_HISTORY, json!({"updates": []}));
    takod.set_reply(method::PRACTICE_OFFER, json!({"items": 3}));
    takod.set_reply(method::PRACTICE_QUICK_ITEM, choice_item("one"));
    takod.set_reply(method::PRACTICE_ANSWER, right());
    takod
}

fn open(in_turn: bool, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod(in_turn), true);
    harness.click("session-retry", cx);
    harness
}

fn a_prompt() -> Value {
    let mut prompt = asked_to_run("p1", ARM, claude_options());
    prompt["session"] = json!(RETRY);
    prompt
}

fn wait(seconds: u64, cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_secs(seconds));
    cx.run_until_parked();
}

fn with_an_offer(cx: &mut TestAppContext) -> Harness {
    let harness = open(true, cx);
    wait(10, cx);
    assert!(harness.is_on_screen("flash-offer", cx));
    harness
}

fn started(cx: &mut TestAppContext) -> Harness {
    let harness = with_an_offer(cx);
    harness.click("flash-start", cx);
    assert!(harness.is_on_screen("flash-round", cx));
    harness
}

fn arms_finish(harness: &Harness, cx: &mut TestAppContext) {
    let ended = json!({"arm": ARM, "stop_reason": "end_turn"});
    harness
        .takod
        .notify_app(method::ARM_TURN_ENDED, Some(ended));
    cx.run_until_parked();
}

fn arms_start(harness: &Harness, cx: &mut TestAppContext) {
    harness
        .takod
        .notify_app(method::ARM_TURN_STARTED, Some(json!({"arm": ARM})));
    cx.run_until_parked();
}

fn offers(harness: &Harness) -> usize {
    harness.calls_to(method::PRACTICE_OFFER)
}

fn answers(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::PRACTICE_ANSWER)
}

fn skips(harness: &Harness) -> usize {
    harness.calls_to(method::PRACTICE_SKIP)
}

fn composer_text(harness: &Harness, cx: &mut TestAppContext) -> String {
    let window = harness.window(cx);
    window
        .update(cx, |workspace, _, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap()
}

fn types(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

#[gpui::test]
fn an_offer_comes_after_ten_quiet_seconds(cx: &mut TestAppContext) {
    let harness = open(true, cx);
    wait(9, cx);
    assert_eq!(offers(&harness), 0);
    press(&harness, "right", cx);
    wait(9, cx);
    assert_eq!(offers(&harness), 0);
    wait(1, cx);
    assert!(harness.is_on_screen("flash-offer", cx));
    let asked = harness.takod.sent(method::PRACTICE_OFFER);
    assert_eq!(asked, [json!({"session": RETRY, "seen": []})]);
}

#[gpui::test]
fn no_offer_comes_with_text_in_the_composer(cx: &mut TestAppContext) {
    let harness = open(true, cx);
    type_in_composer(&harness, "Also", cx);
    wait(60, cx);
    assert_eq!(offers(&harness), 0);
}

#[gpui::test]
fn no_offer_comes_with_no_arm_at_work_or_an_open_question(cx: &mut TestAppContext) {
    let harness = open(false, cx);
    wait(3600, cx);
    assert_eq!(offers(&harness), 0);
    arms_start(&harness, cx);
    ask(&harness, a_prompt(), cx);
    wait(60, cx);
    assert_eq!(offers(&harness), 0);
    close(&harness, "p1", cx);
    wait(9, cx);
    assert_eq!(offers(&harness), 0);
    wait(1, cx);
    assert_eq!(offers(&harness), 1);
}

#[gpui::test]
fn takod_is_asked_once_until_the_arms_start_again(cx: &mut TestAppContext) {
    let takod = takod(true);
    takod.set_reply(method::PRACTICE_OFFER, json!({"items": 0}));
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-retry", cx);
    wait(3600, cx);
    wait(3600, cx);
    assert_eq!(offers(&harness), 1);
    assert!(!harness.is_on_screen("flash-offer", cx));
    arms_finish(&harness, cx);
    arms_start(&harness, cx);
    wait(10, cx);
    assert_eq!(offers(&harness), 2);
}

#[gpui::test]
fn the_offer_never_takes_the_focus_and_tab_reaches_it(cx: &mut TestAppContext) {
    let harness = open(true, cx);
    harness.click("composer-input", cx);
    wait(10, cx);
    assert!(harness.is_on_screen("flash-offer", cx));
    press(&harness, "tab", cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("flash-round", cx));
}

#[gpui::test]
fn a_right_answer_shows_the_next_item_after_a_second(cx: &mut TestAppContext) {
    let harness = started(cx);
    wait(4, cx);
    harness
        .takod
        .set_reply(method::PRACTICE_QUICK_ITEM, choice_item("two"));
    press(&harness, "2", cx);
    assert!(harness.is_on_screen("flash-next", cx));
    assert_eq!(
        answers(&harness),
        [json!({
            "item": {"repo": API, "name": "one"}, "reply": {"kind": "choice", "choice": 1},
            "seconds": 4, "flash_round": RETRY,
        })]
    );
    wait(1, cx);
    assert!(!harness.is_on_screen("flash-next", cx));
    let asked = harness.takod.sent(method::PRACTICE_QUICK_ITEM);
    assert_eq!(asked[1], json!({"seen": [{"repo": API, "name": "one"}]}));
    press(&harness, "1", cx);
    assert_eq!(answers(&harness)[1]["item"]["name"], "two");
}

#[gpui::test]
fn space_and_the_mouse_hold_a_right_answer(cx: &mut TestAppContext) {
    let harness = started(cx);
    press(&harness, "2", cx);
    press(&harness, "space", cx);
    wait(60, cx);
    assert!(harness.is_on_screen("flash-next", cx));
    press(&harness, "space", cx);
    assert!(!harness.is_on_screen("flash-next", cx));
    harness.hover("session-other", cx);
    press(&harness, "2", cx);
    harness.hover("flash-choice-1", cx);
    wait(60, cx);
    assert!(harness.is_on_screen("flash-next", cx));
    harness.click("flash-next", cx);
    assert!(!harness.is_on_screen("flash-next", cx));
}

#[gpui::test]
fn a_wrong_answer_waits_and_the_round_ends_after_three(cx: &mut TestAppContext) {
    let harness = started(cx);
    harness.takod.set_reply(method::PRACTICE_ANSWER, wrong());
    for answered in 1..=3 {
        press(&harness, "1", cx);
        wait(60, cx);
        assert_eq!(answers(&harness).len(), answered);
        assert!(harness.is_on_screen("flash-answer", cx));
        press(&harness, "space", cx);
    }
    assert!(!harness.is_on_screen("flash-round", cx));
    types(&harness, "Go on", cx);
    assert_eq!(composer_text(&harness, cx), "Go on");
    assert_eq!(skips(&harness), 0);
}

#[gpui::test]
fn a_flashcard_flips_and_then_you_rate_it(cx: &mut TestAppContext) {
    let harness = with_an_offer(cx);
    harness
        .takod
        .set_reply(method::PRACTICE_QUICK_ITEM, flashcard());
    harness
        .takod
        .set_reply(method::PRACTICE_ANSWER, result(json!({"kind": "rated"})));
    harness.click("flash-start", cx);
    press(&harness, "2", cx);
    assert!(answers(&harness).is_empty());
    press(&harness, "space", cx);
    assert!(harness.is_on_screen("flash-back", cx));
    assert!(!harness.is_on_screen("flash-skip", cx));
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let card = window.debug_bounds("flash-round").unwrap();
    let last = window.debug_bounds("practice-rating-3").unwrap();
    assert!(last.right() < card.right());
    harness
        .takod
        .set_reply(method::PRACTICE_QUICK_ITEM, choice_item("two"));
    press(&harness, "2", cx);
    let reply = json!({"kind": "rated", "recall": "with_effort"});
    assert_eq!(answers(&harness)[0]["reply"], reply);
    assert!(harness.is_on_screen("flash-choice-1", cx));
}

#[gpui::test]
fn too_hard_and_flag_take_the_item_away_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let harness = started(cx);
    harness.click("flash-too-hard", cx);
    assert!(harness.is_on_screen("flash-aside", cx));
    harness.click("flash-undo", cx);
    assert!(harness.is_on_screen("flash-choice-1", cx));
    harness.click("flash-flag", cx);
    harness.click("flash-next", cx);
    assert!(harness.is_on_screen("flash-choice-1", cx));
    let set = harness.takod.sent(method::PRACTICE_SET_ASIDE);
    let kinds: Vec<&Value> = set.iter().map(|params| &params["to"]["kind"]).collect();
    assert_eq!(kinds, ["too_hard", "back", "flagged"]);
    assert_eq!(skips(&harness), 0);
}

#[gpui::test]
fn skip_and_esc_are_skips_and_the_item_doesnt_come_again_today(cx: &mut TestAppContext) {
    let harness = started(cx);
    harness.click("flash-skip", cx);
    assert_eq!(skips(&harness), 1);
    harness
        .takod
        .set_reply(method::PRACTICE_QUICK_ITEM, choice_item("two"));
    press(&harness, "escape", cx);
    assert_eq!(skips(&harness), 2);
    assert!(!harness.is_on_screen("flash-round", cx));
    arms_finish(&harness, cx);
    arms_start(&harness, cx);
    wait(10, cx);
    let asked = harness.takod.sent(method::PRACTICE_OFFER);
    let one = json!({"repo": API, "name": "one"});
    assert_eq!(asked[1]["seen"], json!([one, one]));
}

#[gpui::test]
fn an_offer_you_ignore_for_half_a_minute_is_a_skip(cx: &mut TestAppContext) {
    let harness = with_an_offer(cx);
    wait(29, cx);
    arms_finish(&harness, cx);
    assert!(!harness.is_on_screen("flash-offer", cx));
    assert_eq!(skips(&harness), 0);
    arms_start(&harness, cx);
    wait(10, cx);
    wait(30, cx);
    arms_finish(&harness, cx);
    assert_eq!(skips(&harness), 1);
}

#[gpui::test]
fn not_now_closes_the_offer(cx: &mut TestAppContext) {
    let harness = with_an_offer(cx);
    harness.click("flash-not-now", cx);
    assert!(!harness.is_on_screen("flash-offer", cx));
    assert_eq!(skips(&harness), 1);
    wait(3600, cx);
    assert_eq!(offers(&harness), 1);
}

#[gpui::test]
fn a_key_for_an_item_never_answers_a_permission_prompt(cx: &mut TestAppContext) {
    let harness = started(cx);
    ask(&harness, a_prompt(), cx);
    assert!(!harness.is_on_screen("flash-round", cx));
    types(&harness, "1", cx);
    assert_eq!(composer_text(&harness, cx), "1");
    assert_eq!(harness.calls_to(method::PERMISSION_ANSWER), 0);
    assert!(answers(&harness).is_empty());
    close(&harness, "p1", cx);
    assert!(harness.is_on_screen("flash-round", cx));
    types(&harness, "2", cx);
    assert_eq!(composer_text(&harness, cx), "12");
}

#[gpui::test]
fn a_guess_that_hides_the_card_doesnt_take_the_key(cx: &mut TestAppContext) {
    let harness = started(cx);
    let mut task = sample_task("plan-running");
    task.guess = Some(Guess {
        question: "Where will the retry go?".to_string(),
        answer_with: AnswerWith::Choice {
            choices: vec!["Here".to_string(), "There".to_string()],
        },
        state: GuessState::Coming,
        seconds: 0,
        arms_before: Vec::new(),
        found_by: None,
    });
    send_task(&harness, &task, cx);
    assert!(!harness.is_on_screen("flash-round", cx));
    task.guess.as_mut().unwrap().state = GuessState::Open;
    send_task(&harness, &task, cx);
    assert!(harness.is_on_screen("guess-card", cx));
    types(&harness, "1", cx);
    assert_eq!(composer_text(&harness, cx), "1");
    assert!(answers(&harness).is_empty());
}

#[gpui::test]
fn the_open_item_stays_when_the_arms_finish(cx: &mut TestAppContext) {
    let harness = started(cx);
    arms_finish(&harness, cx);
    assert!(harness.is_on_screen("flash-arms-are-done", cx));
    press(&harness, "2", cx);
    assert!(harness.is_on_screen("flash-next", cx));
    wait(1, cx);
    assert!(!harness.is_on_screen("flash-round", cx));
    assert_eq!(harness.calls_to(method::PRACTICE_QUICK_ITEM), 1);
}

#[gpui::test]
fn a_compare_next_to_the_open_item_doesnt_hide_it(cx: &mut TestAppContext) {
    let harness = started(cx);
    let in_turn = false;
    let compare = sample_task("compare-open");
    let session = session_info(RETRY, in_turn, Some(&compare));
    harness.takod.set_reply(method::SESSION_GET, session);
    arms_finish(&harness, cx);
    send_task(&harness, &compare, cx);
    assert!(harness.is_on_screen("compare-card", cx));
    assert!(harness.is_on_screen("flash-arms-are-done", cx));
    press(&harness, "2", cx);
    assert_eq!(answers(&harness).len(), 1);
    wait(1, cx);
    assert!(!harness.is_on_screen("flash-round", cx));
}

#[gpui::test]
fn an_idle_hour_draws_nothing_and_asks_at_most_once(cx: &mut TestAppContext) {
    let no_items = || {
        let takod = takod(true);
        takod.set_reply(method::PRACTICE_OFFER, json!({"items": 0}));
        takod
    };
    for (takod, most) in [(takod(false), 0), (no_items(), 1), (takod(true), 1)] {
        let harness = Harness::start_with(cx, takod, true);
        harness.click("session-retry", cx);
        wait(10, cx);
        let view = harness
            .window(cx)
            .read_with(cx, |workspace, _| workspace.session_view().clone())
            .unwrap();
        let mut notified = cx.notifications(&view);
        for _ in 0..60 {
            wait(60, cx);
        }
        assert!(notified.next().now_or_never().is_none());
        assert_eq!(offers(&harness), most);
    }
}

#[gpui::test]
fn no_item_comes_when_the_arms_finish_between_two(cx: &mut TestAppContext) {
    let harness = started(cx);
    press(&harness, "2", cx);
    arms_finish(&harness, cx);
    wait(1, cx);
    assert!(!harness.is_on_screen("flash-round", cx));
}

#[gpui::test]
fn the_card_waits_in_its_session_while_you_are_in_another(cx: &mut TestAppContext) {
    let harness = started(cx);
    wait(3, cx);
    let other = json!({
        "session": OTHER, "folders": ["/w/other"], "repos": [], "mode": "ask", "model": null,
        "arms": [],
    });
    harness.takod.set_reply(method::SESSION_GET, other);
    harness.click("session-other", cx);
    assert!(!harness.is_on_screen("flash-round", cx));
    wait(3600, cx);
    assert_eq!(offers(&harness), 1);
    harness.click("session-retry", cx);
    assert!(harness.is_on_screen("flash-round", cx));
    harness.click("flash-choice-2", cx);
    assert_eq!(answers(&harness)[0]["seconds"], 3);
}

#[gpui::test]
fn an_answer_that_cant_be_saved_opens_the_item_again(cx: &mut TestAppContext) {
    let harness = started(cx);
    let error = RpcError::internal("No space left on device".to_string());
    harness.takod.fail_with(method::PRACTICE_ANSWER, error);
    press(&harness, "2", cx);
    assert!(harness.is_on_screen("flash-trouble", cx));
    harness.takod.set_reply(method::PRACTICE_ANSWER, right());
    press(&harness, "2", cx);
    assert!(!harness.is_on_screen("flash-trouble", cx));
    assert!(harness.is_on_screen("flash-next", cx));
}

#[gpui::test]
fn an_item_that_is_gone_gives_its_place_to_the_next(cx: &mut TestAppContext) {
    let harness = started(cx);
    let gone = RpcError::not_found("practice item", "one");
    assert_eq!(gone.code, code::NOT_FOUND);
    harness.takod.fail_with(method::PRACTICE_ANSWER, gone);
    harness
        .takod
        .set_reply(method::PRACTICE_QUICK_ITEM, choice_item("two"));
    press(&harness, "2", cx);
    harness.takod.set_reply(method::PRACTICE_ANSWER, right());
    for _ in 0..3 {
        assert!(harness.is_on_screen("flash-round", cx));
        press(&harness, "2", cx);
        wait(1, cx);
    }
    assert!(!harness.is_on_screen("flash-round", cx));
}

#[gpui::test]
fn the_source_opens_only_after_you_answer(cx: &mut TestAppContext) {
    let harness = started(cx);
    assert!(!harness.is_on_screen("flash-source", cx));
    let source = json!({"text": "sleep(1)"});
    harness.takod.set_reply(method::PRACTICE_SOURCE, source);
    press(&harness, "2", cx);
    harness.click("flash-source", cx);
    assert!(harness.is_on_screen("practice-popover", cx));
    wait(60, cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("practice-popover", cx));
    assert!(harness.is_on_screen("flash-round", cx));
}

#[gpui::test]
fn with_voiceover_a_right_answer_waits_on_next(cx: &mut TestAppContext) {
    let harness = started(cx);
    turn_on(&harness, cx);
    press(&harness, "2", cx);
    wait(60, cx);
    let shown = tree(&harness, cx);
    assert_eq!(has_the_focus(&shown)["label"], "Right. Next");
    press(&harness, "space", cx);
    assert_eq!(harness.calls_to(method::PRACTICE_QUICK_ITEM), 2);
    assert!(!harness.is_on_screen("flash-next", cx));
    harness.takod.set_reply(method::PRACTICE_ANSWER, wrong());
    press(&harness, "1", cx);
    let shown = tree(&harness, cx);
    let says = "Wrong. The right answer is 3. Next";
    assert_eq!(has_the_focus(&shown)["label"], says);
    press(&harness, "enter", cx);
    assert_eq!(harness.calls_to(method::PRACTICE_QUICK_ITEM), 3);
}

#[gpui::test]
fn a_lost_connection_ends_the_round(cx: &mut TestAppContext) {
    let harness = started(cx);
    harness.set_reachable(false);
    harness.takod.close();
    cx.run_until_parked();
    assert!(!harness.is_on_screen("flash-round", cx));
}
