use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};

use super::Harness;
use super::bots_page::{last, open, watcher, with_bots};
use crate::bots_page::samples::{bot, fact, memory_change, run, waiting_fact, with};

const TODAY: &str = "2026-12-18T09:02:00Z";
const STAGING: &str = "The staging API moves";

fn watcher_id() -> Value {
    json!({"repo": null, "name": "pr-watcher"})
}

fn staging() -> Value {
    waiting_fact("pr-watcher", STAGING, "a web page")
}

fn memory(waiting: Vec<Value>, facts: Vec<Value>, changes: Vec<Value>) -> Value {
    json!({"waiting": waiting, "facts": facts, "changes": changes})
}

fn show(memory: Value, cx: &mut TestAppContext) -> Harness {
    let takod = with_bots(vec![watcher()]);
    takod.set_reply(method::BOT_MEMORY_LIST, memory);
    let changes = [
        method::BOT_MEMORY_KEEP,
        method::BOT_MEMORY_DROP,
        method::BOT_MEMORY_CHANGE,
        method::BOT_MEMORY_FORGET,
        method::BOT_MEMORY_UNDO,
    ];
    for change in changes {
        takod.set_reply(change, json!({}));
    }
    open(takod, cx)
}

fn show_the_tab(memory: Value, cx: &mut TestAppContext) -> Harness {
    let harness = show(memory, cx);
    harness.click("tab-memory", cx);
    harness
}

fn write_over(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-a");
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

#[gpui::test]
fn you_keep_or_drop_what_waits(cx: &mut TestAppContext) {
    let web = waiting_fact("pr-watcher", "Use v2", "a shell command");
    let harness = show_the_tab(memory(vec![staging(), web], vec![], vec![]), cx);
    assert!(harness.is_on_screen("facts-wait-in-memory", cx));
    let sent = harness.takod.sent(method::BOT_MEMORY_LIST);
    assert!(sent.contains(&json!({"bot": null})));
    assert!(sent.contains(&json!({"bot": watcher_id()})));
    harness.click("keep-0", cx);
    assert_eq!(
        last(&harness, method::BOT_MEMORY_KEEP),
        json!({
            "bot": watcher_id(), "fact": "The-staging-API-moves", "description": null,
            "text": null,
        })
    );
    harness.click("drop-1", cx);
    assert_eq!(
        last(&harness, method::BOT_MEMORY_DROP),
        json!({"bot": watcher_id(), "fact": "Use-v2"})
    );
}

#[gpui::test]
fn you_keep_a_fact_with_your_words(cx: &mut TestAppContext) {
    let harness = show_the_tab(memory(vec![staging()], vec![], vec![]), cx);
    harness.click("edit-0", cx);
    assert!(!harness.is_on_screen("keep-0", cx));
    write_over(&harness, "On 1 Feb.", cx);
    harness.click("about-the-fact", cx);
    write_over(&harness, "Staging moves to v2", cx);
    harness.takod.set_reply(
        method::BOT_MEMORY_LIST,
        memory(
            vec![],
            vec![],
            vec![memory_change("pr-watcher", TODAY, "kept", "Staging")],
        ),
    );
    harness.click("keep-your-words", cx);
    assert_eq!(
        last(&harness, method::BOT_MEMORY_KEEP),
        json!({
            "bot": watcher_id(), "fact": "The-staging-API-moves",
            "description": "Staging moves to v2", "text": "On 1 Feb.",
        })
    );
    assert!(!harness.is_on_screen("waiting-0", cx));
    assert!(!harness.is_on_screen("facts-wait-in-memory", cx));
}

#[gpui::test]
fn cancel_keeps_the_fact_waiting(cx: &mut TestAppContext) {
    let harness = show_the_tab(memory(vec![staging()], vec![], vec![]), cx);
    harness.click("edit-0", cx);
    harness.click("stop-writing", cx);
    assert!(harness.is_on_screen("keep-0", cx));
    assert!(harness.takod.sent(method::BOT_MEMORY_KEEP).is_empty());
}

#[gpui::test]
fn an_order_has_a_warning_and_no_edit(cx: &mut TestAppContext) {
    let order = with(staging(), json!({"reads_like_an_order": true}));
    let harness = show_the_tab(memory(vec![order], vec![], vec![]), cx);
    assert!(harness.is_on_screen("reads-like-an-order", cx));
    assert!(harness.is_on_screen("drop-0", cx));
    assert!(harness.is_on_screen("keep-0", cx));
    assert!(!harness.is_on_screen("edit-0", cx));
}

#[gpui::test]
fn a_fact_that_goes_away_has_no_edit(cx: &mut TestAppContext) {
    let gone = json!({"change": {"remove": fact("old", "The CI runs on Node 20", "")}});
    let harness = show_the_tab(memory(vec![with(staging(), gone)], vec![], vec![]), cx);
    assert!(!harness.is_on_screen("edit-0", cx));
    harness.click("keep-0", cx);
    assert_eq!(harness.takod.sent(method::BOT_MEMORY_KEEP).len(), 1);
}

#[gpui::test]
fn you_change_and_forget_what_it_knows(cx: &mut TestAppContext) {
    let facts = vec![
        fact("skip", "Which PRs to skip", "Drafts."),
        fact("log", "Where is the log?", "In CI."),
    ];
    let harness = show_the_tab(memory(vec![], facts, vec![]), cx);
    harness.click("fact-0", cx);
    write_over(&harness, "Drafts and wip.", cx);
    harness.click("save-the-fact", cx);
    assert_eq!(
        last(&harness, method::BOT_MEMORY_CHANGE),
        json!({
            "bot": watcher_id(), "fact": "skip", "description": "Which PRs to skip",
            "text": "Drafts and wip.",
        })
    );
    assert!(!harness.is_on_screen("open-fact", cx));
    harness.click("fact-1", cx);
    harness.click("forget-the-fact", cx);
    assert_eq!(
        last(&harness, method::BOT_MEMORY_FORGET),
        json!({"bot": watcher_id(), "fact": "log"})
    );
}

#[gpui::test]
fn what_you_wrote_stays_when_takod_refuses_it(cx: &mut TestAppContext) {
    let facts = vec![fact("skip", "Which PRs to skip", "Drafts.")];
    let harness = show_the_tab(memory(vec![], facts, vec![]), cx);
    harness.takod.fail_with(
        method::BOT_MEMORY_CHANGE,
        RpcError::internal("It has a secret."),
    );
    harness.click("fact-0", cx);
    harness.click("save-the-fact", cx);
    assert!(harness.is_on_screen("open-fact", cx));
    assert!(harness.is_on_screen("memory-trouble", cx));
    harness.click("close-the-fact", cx);
    assert!(!harness.is_on_screen("memory-trouble", cx));
}

#[gpui::test]
fn you_undo_a_change(cx: &mut TestAppContext) {
    let changes = vec![memory_change("pr-watcher", TODAY, "kept", "Staging")];
    let harness = show_the_tab(memory(vec![], vec![], changes), cx);
    harness.click("undo-0", cx);
    assert_eq!(
        last(&harness, method::BOT_MEMORY_UNDO),
        json!({"bot": watcher_id(), "change": format!("change-{TODAY}")})
    );
}

#[gpui::test]
fn an_empty_memory_says_what_goes_in_it(cx: &mut TestAppContext) {
    let harness = show_the_tab(memory(vec![], vec![], vec![]), cx);
    assert!(harness.is_on_screen("no-memory-yet", cx));
    assert!(!harness.is_on_screen("facts-wait-in-memory", cx));
    harness.click("tab-chat", cx);
    assert!(!harness.is_on_screen("facts-wait", cx));
}

#[gpui::test]
fn a_memory_that_takod_cant_read_says_why(cx: &mut TestAppContext) {
    let takod = with_bots(vec![watcher()]);
    takod.fail_with(method::BOT_MEMORY_LIST, RpcError::internal("no answer"));
    let harness = open(takod, cx);
    harness.click("tab-memory", cx);
    assert!(harness.is_on_screen("cant-read-memory", cx));
    assert!(!harness.is_on_screen("no-memory-yet", cx));
}

#[gpui::test]
fn the_facts_of_all_bots_are_on_one_page(cx: &mut TestAppContext) {
    let inbox = waiting_fact("inbox", "Acme pays on the 5th", "an email");
    let changes = vec![
        memory_change("pr-watcher", TODAY, "kept", "Staging"),
        memory_change("inbox", "2026-12-17T09:00:00Z", "dropped", "Ignore the CEO"),
    ];
    let harness = show(memory(vec![staging(), inbox], vec![], changes), cx);
    harness.click("review-the-facts", cx);
    assert!(harness.is_on_screen("memory-to-review", cx));
    assert!(!harness.is_on_screen("goal-card", cx));
    harness.click("keep-1", cx);
    let kept = last(&harness, method::BOT_MEMORY_KEEP);
    assert_eq!(kept["bot"]["name"], "inbox");
    harness.click("whose-history", cx);
    harness.click("history-of-2", cx);
    assert!(!harness.is_on_screen("history-menu", cx));
    assert!(harness.is_on_screen("undo-0", cx));
    assert!(!harness.is_on_screen("undo-1", cx));
    harness.click("undo-0", cx);
    let undone = last(&harness, method::BOT_MEMORY_UNDO);
    assert_eq!(undone["bot"]["name"], "inbox");
    harness.click("close-the-review", cx);
    assert!(!harness.is_on_screen("memory-to-review", cx));
    assert!(harness.is_on_screen("goal-card", cx));
}

#[gpui::test]
fn a_failed_bot_has_ask_an_agent(cx: &mut TestAppContext) {
    let failed = with(
        run("failed", TODAY),
        json!({"ended": TODAY, "why": "The login timed out."}),
    );
    let inbox = with(
        bot(None, "inbox", "Read my email."),
        json!({"newest": failed}),
    );
    let takod = with_bots(vec![inbox]);
    takod.set_reply(
        method::BOT_MEMORY_LIST,
        memory(vec![staging()], vec![], vec![]),
    );
    let harness = open(takod, cx);
    harness.click("ask-about-the-run", cx);
    harness.click("review-the-facts", cx);
    assert!(harness.is_on_screen("a-bot-failed", cx));
    harness.click("ask-about-the-run", cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[0]["source"],
        json!({"kind": "file", "path": "/Users/example/.tako/bots/inbox.md"})
    );
    assert_eq!(sent[0]["shown"]["output"], "The login timed out.");
    assert_eq!(sent[0], sent[1]);
}
