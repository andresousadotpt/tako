use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use serde_json::{Value, json};
use tako_protocol::{RpcError, code, method};

use super::buttons::opens_and_closes;
use super::{API_FOLDER, Harness, WEB_FOLDER, api_session, listed_arm, type_in_composer};
use crate::labels::keep_rule as labels;

const API: &str = "github.com/acme/api";
const WEB: &str = "github.com/acme/web";
const PROMPT: &str = "Add retry. A write must never go out twice.";
const RULE: &str = "A write must never go out twice.";
const FILE: &str = "/Users/example/.tako/repos/api/knowledge.md";

fn with_two_repos(cx: &mut TestAppContext) -> Harness {
    let harness = super::open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    let mut session = api_session(vec![listed_arm("codex-1", "codex", false)]);
    session["folders"] = json!([API_FOLDER, WEB_FOLDER]);
    session["repos"] = json!([
        {"repo": API, "folder": API_FOLDER},
        {"repo": WEB, "folder": WEB_FOLDER},
    ]);
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(session));
    cx.run_until_parked();
    harness.takod.set_reply(
        method::BUSINESS_KNOWLEDGE_FIND,
        json!({"found": {"repo": API, "rule": RULE}}),
    );
    harness.takod.set_reply(
        method::BUSINESS_KNOWLEDGE_KEEP,
        json!({"rule": RULE, "file": FILE}),
    );
    harness
}

fn say_the_rule(harness: &Harness, cx: &mut TestAppContext) {
    type_in_composer(harness, PROMPT, cx);
    harness.click("send-button", cx);
    let said = json!({
        "arm": "codex-1",
        "update": {
            "sessionUpdate": "user_message_chunk",
            "content": {"type": "text", "text": PROMPT},
        },
    });
    harness.takod.notify_app(method::ARM_UPDATE, Some(said));
    cx.run_until_parked();
}

fn asked(cx: &mut TestAppContext) -> Harness {
    let harness = with_two_repos(cx);
    say_the_rule(&harness, cx);
    assert!(harness.is_on_screen("keep-this-rule", cx));
    harness
}

fn kept_in(repo: &str, rule: &str) -> Value {
    json!({"session": "api", "repo": repo, "rule": rule})
}

fn type_the_rule(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    harness.click("rule-to-keep", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-a");
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn select_and_right_click(harness: &Harness, line: &'static str, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let bounds = window.debug_bounds(line).expect("the line isn't on screen");
    let start = point(bounds.left() + px(1.), bounds.center().y);
    let end = point(bounds.right() - px(1.), bounds.center().y);
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    let inside = point(bounds.left() + px(20.), bounds.center().y);
    window.simulate_mouse_down(inside, MouseButton::Right, Modifiers::none());
    window.simulate_mouse_up(inside, MouseButton::Right, Modifiers::none());
    window.run_until_parked();
}

#[gpui::test]
fn a_rule_in_your_prompt_is_kept_and_taken_back(cx: &mut TestAppContext) {
    let harness = asked(cx);
    assert_eq!(
        harness.takod.sent(method::BUSINESS_KNOWLEDGE_FIND),
        [json!({"session": "api", "prompt": PROMPT})]
    );
    harness.click("keep-the-rule", cx);
    let kept = [kept_in(API, RULE)];
    assert_eq!(harness.takod.sent(method::BUSINESS_KNOWLEDGE_KEEP), kept);
    assert!(harness.is_on_screen("rule-kept", cx));
    harness.click("take-back-the-rule", cx);
    let taken_back = harness.takod.sent(method::BUSINESS_KNOWLEDGE_TAKE_BACK);
    assert_eq!(taken_back, kept);
    assert!(!harness.is_on_screen("rule-kept", cx));
}

#[gpui::test]
fn a_prompt_with_no_rule_shows_no_card(cx: &mut TestAppContext) {
    let harness = with_two_repos(cx);
    harness
        .takod
        .set_reply(method::BUSINESS_KNOWLEDGE_FIND, json!({"found": null}));
    say_the_rule(&harness, cx);
    assert!(!harness.is_on_screen("keep-this-rule", cx));
}

#[gpui::test]
fn you_can_change_the_words_and_the_repo_first(cx: &mut TestAppContext) {
    let harness = asked(cx);
    harness.click("repo-of-the-rule", cx);
    harness.click("repo-to-keep-in-1", cx);
    assert!(!harness.is_on_screen("repo-to-keep-in-1", cx));
    type_the_rule(&harness, "Writes go out once.", cx);
    harness.click("keep-the-rule", cx);
    assert_eq!(
        harness.takod.sent(method::BUSINESS_KNOWLEDGE_KEEP),
        [kept_in(WEB, "Writes go out once.")]
    );
}

#[gpui::test]
fn no_makes_the_card_go_away(cx: &mut TestAppContext) {
    let harness = asked(cx);
    harness.click("dont-keep-the-rule", cx);
    assert!(!harness.is_on_screen("keep-this-rule", cx));
}

#[gpui::test]
fn the_card_goes_away_when_you_go_on_typing(cx: &mut TestAppContext) {
    let harness = asked(cx);
    type_in_composer(&harness, "N", cx);
    assert!(!harness.is_on_screen("keep-this-rule", cx));
}

#[gpui::test]
fn a_kept_rule_stays_when_you_go_on_typing(cx: &mut TestAppContext) {
    let harness = asked(cx);
    harness.click("keep-the-rule", cx);
    type_in_composer(&harness, "N", cx);
    assert!(harness.is_on_screen("rule-kept", cx));
}

#[gpui::test]
fn a_line_with_a_secret_waits_until_you_change_it(cx: &mut TestAppContext) {
    let harness = asked(cx);
    harness.takod.fail_with(
        method::BUSINESS_KNOWLEDGE_KEEP,
        RpcError::new(code::HAS_A_SECRET, labels::HAS_A_SECRET),
    );
    harness.click("keep-the-rule", cx);
    assert!(harness.is_on_screen("rule-not-kept", cx));
    harness.click("keep-the-rule", cx);
    assert_eq!(harness.calls_to(method::BUSINESS_KNOWLEDGE_KEEP), 1);
    type_the_rule(&harness, "Staging has its own login.", cx);
    assert!(!harness.is_on_screen("rule-not-kept", cx));
    harness.click("keep-the-rule", cx);
    assert_eq!(harness.calls_to(method::BUSINESS_KNOWLEDGE_KEEP), 2);
}

#[gpui::test]
fn a_rule_tako_cant_save_offers_an_agent(cx: &mut TestAppContext) {
    let harness = asked(cx);
    harness.takod.fail_with(
        method::BUSINESS_KNOWLEDGE_KEEP,
        RpcError::internal("tako can't save the rule: No space left on device."),
    );
    harness.click("keep-the-rule", cx);
    assert!(harness.is_on_screen("rule-not-kept", cx));
    harness.click("ask-about-the-rule", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).remove(0);
    assert_eq!(
        asked["source"],
        json!({"kind": "business_knowledge", "session": "api", "repo": API})
    );
}

#[gpui::test]
fn a_selected_line_can_be_kept_from_the_menu(cx: &mut TestAppContext) {
    let harness = with_two_repos(cx);
    select_and_right_click(&harness, "entry-2", cx);
    harness.click("keep-the-selection", cx);
    assert!(harness.is_on_screen("keep-this-rule", cx));
    harness.click("keep-the-rule", cx);
    assert_eq!(
        harness.takod.sent(method::BUSINESS_KNOWLEDGE_KEEP),
        [kept_in(API, "I found withRetry().")]
    );
}

#[gpui::test]
fn copy_in_the_menu_copies_your_own_prompt(cx: &mut TestAppContext) {
    let harness = with_two_repos(cx);
    select_and_right_click(&harness, "your-words", cx);
    harness.click("copy-the-selection", cx);
    assert!(!harness.is_on_screen("copy-the-selection", cx));
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("Add retry with backoff."));
}

#[gpui::test]
fn a_right_click_with_nothing_selected_shows_no_menu(cx: &mut TestAppContext) {
    let harness = with_two_repos(cx);
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let bounds = window.debug_bounds("entry-2").unwrap();
    window.simulate_mouse_down(bounds.center(), MouseButton::Right, Modifiers::none());
    window.run_until_parked();
    assert!(!harness.is_on_screen("copy-the-selection", cx));
}

#[gpui::test]
fn a_second_click_closes_the_menu_of_repos(cx: &mut TestAppContext) {
    let harness = asked(cx);
    opens_and_closes(&harness, "repo-of-the-rule", "repos-to-keep-in", cx);
}
