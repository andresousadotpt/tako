use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::buttons::press;
use super::{Harness, session};
use crate::bots_page::samples::{NOW, bot, broken, list, run, with, with_fields};
use crate::workspace::Selection;

const API: &str = "github.com/acme/api";
const WEB: &str = "github.com/acme/web";

pub(super) fn watcher() -> Value {
    bot(None, "pr-watcher", "Watch my open PRs.")
}

pub(super) fn watcher_id() -> Value {
    json!({"bot": {"repo": null, "name": "pr-watcher"}})
}

pub(super) fn with_bots(bots: Vec<Value>) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_reply(method::BOT_LIST, list(bots));
    takod
}

pub(super) fn open(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod, true);
    let window = harness.window(cx);
    window
        .update(cx, |workspace, _, cx| {
            let page = workspace.bots_page().clone();
            page.update(cx, |page, _| page.set_the_clock(NOW));
        })
        .unwrap();
    harness.click("page-bots", cx);
    harness
}

pub(super) fn last(harness: &Harness, method: &str) -> Value {
    harness.takod.sent(method).pop().unwrap()
}

pub(super) fn changed(harness: &Harness, bots: Vec<Value>, cx: &mut TestAppContext) {
    harness.takod.set_reply(method::BOT_LIST, list(bots));
    harness.takod.notify_app(method::BOT_CHANGED, None);
    cx.run_until_parked();
}

#[gpui::test]
fn the_first_bot_is_open_and_a_click_opens_another(cx: &mut TestAppContext) {
    let repos = bot(Some(API), "fix-ci", "Fix CI.");
    let harness = open(with_bots(vec![watcher(), repos]), cx);
    assert!(harness.is_on_screen("bot-pr-watcher", cx));
    assert!(harness.is_on_screen("goal-card", cx));
    harness
        .takod
        .set_reply(method::BOT_RUN, json!({"run": "one"}));
    harness.click("start-the-bot", cx);
    assert_eq!(
        last(&harness, method::BOT_RUN),
        json!({"bot": {"repo": API, "name": "fix-ci"}})
    );
    harness.click("bot-pr-watcher", cx);
    harness.click("start-the-bot", cx);
    assert_eq!(last(&harness, method::BOT_RUN), watcher_id());
}

#[gpui::test]
fn a_bot_that_works_can_be_stopped(cx: &mut TestAppContext) {
    let harness = open(with_bots(vec![watcher()]), cx);
    assert!(!harness.is_on_screen("bot-state", cx));
    let newest = run("working", "2026-12-18T11:58:00Z");
    let working = with(watcher(), json!({"newest": newest}));
    changed(&harness, vec![working], cx);
    assert!(harness.is_on_screen("bot-state", cx));
    assert!(!harness.is_on_screen("start-the-bot", cx));
    harness.click("stop-the-bot", cx);
    assert_eq!(last(&harness, method::BOT_STOP), watcher_id());
}

#[gpui::test]
fn a_bot_from_a_repo_starts_off_until_you_turn_it_on(cx: &mut TestAppContext) {
    let off = with(bot(Some(API), "fix-ci", "Fix CI."), json!({"on": false}));
    let harness = open(with_bots(vec![off]), cx);
    let on = json!({"bot": {"repo": API, "name": "fix-ci"}, "on": true});
    harness.click("turn-github.com/acme/api/fix-ci", cx);
    assert_eq!(last(&harness, method::BOT_SET_ON), on);
    assert!(!harness.is_on_screen("start-the-bot", cx));
    harness.click("turn-it-on", cx);
    assert_eq!(harness.takod.sent(method::BOT_SET_ON), [on.clone(), on]);
}

#[gpui::test]
fn why_a_bot_cant_start_shows_above_the_message_box(cx: &mut TestAppContext) {
    let harness = open(with_bots(vec![watcher()]), cx);
    harness.takod.fail_with(
        method::BOT_RUN,
        RpcError::invalid_request("3 bots work already. Stop one, or try again later."),
    );
    harness.click("start-the-bot", cx);
    assert!(harness.is_on_screen("bot-trouble", cx));
}

#[gpui::test]
fn the_sidebar_says_how_many_bots_are_stuck(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, with_bots(vec![watcher()]), true);
    assert!(!harness.is_on_screen("stuck-bots", cx));
    let newest = run("stuck", "2026-12-18T11:58:00Z");
    changed(
        &harness,
        vec![with(watcher(), json!({"newest": newest}))],
        cx,
    );
    assert!(harness.is_on_screen("stuck-bots", cx));
}

#[gpui::test]
fn a_missing_server_leads_to_your_mcp_servers(cx: &mut TestAppContext) {
    let needs = with(watcher(), json!({"missing_server": "linear"}));
    let harness = open(with_bots(vec![needs]), cx);
    assert!(harness.is_on_screen("needs-a-server", cx));
    harness.click("add-the-server", cx);
    assert!(harness.is_on_screen("settings-page", cx));
}

#[gpui::test]
fn an_agent_can_look_at_a_bot_file_that_tako_cant_read(cx: &mut TestAppContext) {
    let wrong = broken(watcher(), 4, "\"hourly\" isn't a trigger.");
    let harness = open(with_bots(vec![wrong]), cx);
    assert!(harness.is_on_screen("cant-read-a-bot", cx));
    assert!(!harness.is_on_screen("goal-card", cx));
    harness.click("ask-about-the-file", cx);
    let asked = last(&harness, method::ERROR_ASK);
    assert_eq!(
        asked["source"],
        json!({"kind": "file", "path": "/Users/example/.tako/bots/pr-watcher.md"})
    );
    assert_eq!(asked["shown"]["message"], "tako can't read pr-watcher.md");
}

#[gpui::test]
fn review_opens_the_trust_question_for_a_repos_bots(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("one", "/Users/example/repos/web")]);
    takod.set_reply(
        method::BOT_LIST,
        json!({"bots": [], "not_trusted": [
            {"repo": WEB, "folder": "/Users/example/repos/web", "count": 2},
        ]}),
    );
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("review-github.com/acme/web", cx));
    harness.click("review-the-repo", cx);
    assert!(matches!(harness.selection(cx), Selection::Session(_)));
}

#[gpui::test]
fn the_menu_turns_a_bot_off_with_the_keyboard(cx: &mut TestAppContext) {
    let harness = open(with_bots(vec![watcher()]), cx);
    harness.click("bot-more", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("bot-menu", cx));
    harness.click("bot-more", cx);
    press(&harness, "down down down enter", cx);
    assert_eq!(
        last(&harness, method::BOT_SET_ON),
        json!({"bot": {"repo": null, "name": "pr-watcher"}, "on": false})
    );
    assert!(!harness.is_on_screen("bot-menu", cx));
}

#[gpui::test]
fn a_narrow_window_shows_the_list_or_one_bot(cx: &mut TestAppContext) {
    let harness = open(with_bots(vec![watcher()]), cx);
    assert!(!harness.is_on_screen("back-to-the-bots", cx));
    let window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_resize(size(px(760.), px(700.)));
    cx.run_until_parked();
    assert!(harness.is_on_screen("bots-list", cx));
    assert!(!harness.is_on_screen("goal-card", cx));
    harness.click("bot-pr-watcher", cx);
    assert!(harness.is_on_screen("goal-card", cx));
    assert!(!harness.is_on_screen("bots-list", cx));
    assert!(harness.fits_the_window("goal-card", cx));
    harness.click("back-to-the-bots", cx);
    assert!(harness.is_on_screen("bots-list", cx));
}

#[gpui::test]
fn a_list_that_takod_cant_give_can_be_asked_for_again(cx: &mut TestAppContext) {
    let takod = with_bots(vec![watcher()]);
    takod.fail_with(method::BOT_LIST, RpcError::internal("no answer"));
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("cant-list-bots", cx));
    harness
        .takod
        .set_reply(method::BOT_LIST, list(vec![watcher()]));
    harness.click("list-again", cx);
    assert!(harness.is_on_screen("goal-card", cx));
}

#[gpui::test]
fn a_bot_that_was_deleted_leaves_the_page(cx: &mut TestAppContext) {
    let other = bot(None, "inbox-triage", "Read my email.");
    let harness = open(with_bots(vec![watcher(), other.clone()]), cx);
    harness.click("bot-pr-watcher", cx);
    changed(&harness, vec![other], cx);
    assert!(!harness.is_on_screen("bot-pr-watcher", cx));
    assert!(harness.is_on_screen("goal-card", cx));
    changed(&harness, Vec::new(), cx);
    assert!(harness.is_on_screen("no-bots-yet", cx));
}

#[gpui::test]
fn a_bot_says_when_only_the_agent_has_a_sandbox(cx: &mut TestAppContext) {
    let pulls = json!({"trigger": {"by": "your_pull_requests", "every_ms": 60000}});
    let takod = with_bots(vec![with_fields(watcher(), pulls)]);
    takod.set_reply(
        method::SANDBOX_CHECK,
        json!({"state": "missing", "reason": "sandbox-exec isn't on this Mac."}),
    );
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("agent-sandbox-only", cx));
}
