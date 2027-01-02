use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::types::InvalidParamsData;
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::Harness;
use super::bots_page::{changed, last, open, watcher, with_bots};
use super::buttons::press;
use crate::bots_page::samples::{bot, list, with, with_fields};

const API: &str = "github.com/acme/api";
const API_FOLDER: &str = "/Users/example/repos/api";

fn with_a_repo(bots: Vec<Value>) -> Arc<FakeTakod> {
    let takod = with_bots(bots);
    takod.set_reply(
        method::REPO_LIST,
        json!({"repos": [{"repo": API, "folders": [API_FOLDER]}], "last_used": {}}),
    );
    takod
}

fn type_in(harness: &Harness, field: &'static str, text: &str, cx: &mut TestAppContext) {
    harness.click(field, cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-a");
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn write_a_goal(takod: Arc<FakeTakod>, goal: &str, cx: &mut TestAppContext) -> Harness {
    let harness = open(takod, cx);
    harness.click("new-bot", cx);
    type_in(&harness, "goal-of-a-bot", goal, cx);
    harness
}

fn create(harness: &Harness, cx: &mut TestAppContext) -> Value {
    harness.click("create-the-bot", cx);
    last(harness, method::BOT_ADD)
}

#[gpui::test]
fn a_goal_is_enough_for_a_new_bot(cx: &mut TestAppContext) {
    let harness = open(with_a_repo(vec![watcher()]), cx);
    harness.click("new-bot", cx);
    harness.click("create-the-bot", cx);
    assert_eq!(harness.calls_to(method::BOT_ADD), 0);
    type_in(&harness, "goal-of-a-bot", "Read my new emails.", cx);
    let made = bot(None, "read-new-emails", "Read my new emails.");
    harness
        .takod
        .set_reply(method::BOT_LIST, list(vec![watcher(), made]));
    assert_eq!(
        create(&harness, cx),
        json!({
            "name": "read-new-emails", "goal": "Read my new emails.",
            "trigger": {"by": "you"}, "place": {"kind": "you", "repo": null},
        })
    );
    assert!(!harness.is_on_screen("bot-form", cx));
    harness.click("start-the-bot", cx);
    assert_eq!(
        last(&harness, method::BOT_RUN)["bot"]["name"],
        "read-new-emails"
    );
}

#[gpui::test]
fn your_own_name_stays_when_the_goal_changes(cx: &mut TestAppContext) {
    let harness = write_a_goal(with_a_repo(vec![]), "Read my new emails.", cx);
    type_in(&harness, "name-of-a-bot", "inbox", cx);
    type_in(&harness, "goal-of-a-bot", "Sort my email.\nThen stop.", cx);
    press(&harness, "enter", cx);
    assert_eq!(harness.calls_to(method::BOT_ADD), 0);
    let made = create(&harness, cx);
    assert_eq!(made["name"], "inbox");
    assert_eq!(made["goal"], "Sort my email.\nThen stop.");
}

#[gpui::test]
fn a_name_you_have_or_that_isnt_one_stops_create(cx: &mut TestAppContext) {
    let harness = write_a_goal(with_a_repo(vec![watcher()]), "Watch my PRs.", cx);
    for wrong in ["pr-watcher", "PR watcher"] {
        type_in(&harness, "name-of-a-bot", wrong, cx);
        assert!(harness.is_on_screen("name-cant-be", cx), "{wrong}");
        harness.click("create-the-bot", cx);
    }
    assert_eq!(harness.calls_to(method::BOT_ADD), 0);
    harness.click("whose-bot", cx);
    harness.click("pick-api", cx);
    type_in(&harness, "name-of-a-bot", "pr-watcher", cx);
    assert!(!harness.is_on_screen("name-cant-be", cx));
    assert_eq!(
        create(&harness, cx)["place"],
        json!({"kind": "repo", "folder": API_FOLDER})
    );
}

#[gpui::test]
fn a_bot_starts_at_set_times(cx: &mut TestAppContext) {
    let harness = write_a_goal(with_a_repo(vec![]), "Bump versions.", cx);
    harness.click("starts-at-set-times", cx);
    assert!(harness.is_on_screen("when-it-runs", cx));
    harness.click("day-of-the-week", cx);
    press(&harness, "escape", cx);
    assert!(harness.is_on_screen("bot-form", cx));
    harness.click("every-hour", cx);
    assert_eq!(
        create(&harness, cx)["trigger"],
        json!({"by": "cron", "cron": "0 * * * *"})
    );
}

#[gpui::test]
fn a_bot_that_watches_your_prs_needs_a_repo(cx: &mut TestAppContext) {
    let harness = write_a_goal(with_a_repo(vec![]), "Watch my PRs.", cx);
    harness.click("starts-with-a-change", cx);
    assert!(harness.is_on_screen("needs-a-repo", cx));
    harness.click("create-the-bot", cx);
    assert_eq!(harness.calls_to(method::BOT_ADD), 0);
    harness.click("add-a-repo", cx);
    harness.click("pick-api", cx);
    harness.click("remove-the-repo", cx);
    assert!(harness.is_on_screen("needs-a-repo", cx));
    harness.click("add-a-repo", cx);
    harness.click("pick-api", cx);
    let made = create(&harness, cx);
    assert_eq!(
        made["trigger"],
        json!({"by": "your_pull_requests", "every": "1m"})
    );
    assert_eq!(made["place"], json!({"kind": "you", "repo": API_FOLDER}));
}

#[gpui::test]
fn a_bot_watches_a_command(cx: &mut TestAppContext) {
    let harness = write_a_goal(with_a_repo(vec![]), "Watch staging.", cx);
    harness.click("starts-with-a-change", cx);
    harness.click("watches-a-command", cx);
    harness.click("create-the-bot", cx);
    assert_eq!(harness.calls_to(method::BOT_ADD), 0);
    type_in(&harness, "command-of-a-bot", "./status.sh", cx);
    harness.click("how-often", cx);
    harness.click("choice-1 h", cx);
    assert_eq!(
        create(&harness, cx)["trigger"],
        json!({"by": "command", "run": "./status.sh", "every": "1h"})
    );
}

fn from_github(reached: Option<&str>) -> Value {
    let triage = bot(Some(API), "issue-triage", "Sort issues.");
    let events = json!({"trigger": {"by": "webhook", "events": ["issues"]}});
    let webhook = json!({"webhook": {
        "url": "http://127.0.0.1:47130/github/8f2c", "secret": "bot-webhook-8f2c",
        "has_secret": false, "cant_listen": null, "reached": reached,
    }});
    with(with_fields(triage, events), webhook)
}

fn connect_github(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    takod.set_reply(
        method::BOT_ADD,
        json!({"bot": {"repo": API, "name": "issue-triage"}}),
    );
    let harness = write_a_goal(takod, "Sort issues.", cx);
    harness.click("starts-from-github", cx);
    harness.click("event-issue_comment", cx);
    harness.click("more-events", cx);
    harness.click("event-push", cx);
    harness
        .takod
        .set_reply(method::BOT_LIST, list(vec![from_github(None)]));
    assert_eq!(
        create(&harness, cx)["trigger"],
        json!({"by": "webhook", "events": ["issues", "push"]})
    );
    harness
}

#[gpui::test]
fn github_gets_an_address_and_a_secret_that_shows_once(cx: &mut TestAppContext) {
    let harness = connect_github(with_a_repo(vec![]), cx);
    assert!(harness.is_on_screen("webhook-steps", cx));
    let saved = last(&harness, method::SECRET_SET);
    assert_eq!(saved["name"], "bot-webhook-8f2c");
    let secret = saved["value"].as_str().unwrap();
    assert_eq!(secret.len(), 64);
    harness.click("copy-the-secret", cx);
    let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
    assert_eq!(copied.as_deref(), Some(secret));
    harness.click("copy-the-address", cx);
    let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
    assert_eq!(
        copied.as_deref(),
        Some("http://127.0.0.1:47130/github/8f2c")
    );
    harness.click("open-github", cx);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/acme/api/settings/hooks/new")
    );
    assert!(harness.is_on_screen("waits-for-github", cx));
    changed(
        &harness,
        vec![from_github(Some("2026-12-18T09:12:00Z"))],
        cx,
    );
    assert!(harness.is_on_screen("github-reached-tako", cx));
    assert_eq!(harness.calls_to(method::SECRET_SET), 1);
    harness.click("close-the-steps", cx);
    assert!(!harness.is_on_screen("webhook-steps", cx));
}

#[gpui::test]
fn a_secret_that_cant_be_saved_can_be_tried_again(cx: &mut TestAppContext) {
    let takod = with_a_repo(vec![]);
    takod.fail_with(
        method::SECRET_SET,
        RpcError::internal("The Keychain is locked."),
    );
    let harness = connect_github(takod, cx);
    assert!(harness.is_on_screen("cant-save-the-secret", cx));
    assert!(!harness.is_on_screen("copy-the-secret", cx));
    harness.takod.set_reply(method::SECRET_SET, json!({}));
    harness.click("make-a-new-secret", cx);
    assert!(harness.is_on_screen("copy-the-secret", cx));
}

#[gpui::test]
fn what_takod_refuses_shows_at_its_field(cx: &mut TestAppContext) {
    let harness = write_a_goal(with_a_repo(vec![]), "Watch staging.", cx);
    let data = InvalidParamsData {
        field: "name".to_string(),
    };
    harness.takod.fail_with(
        method::BOT_ADD,
        RpcError {
            data: serde_json::to_value(data).ok(),
            ..RpcError::new(code::INVALID_PARAMS, "A bot can't be named local.")
        },
    );
    type_in(&harness, "name-of-a-bot", "local", cx);
    harness.click("create-the-bot", cx);
    assert!(harness.is_on_screen("cant-create-the-bot", cx));
    type_in(&harness, "name-of-a-bot", "locals", cx);
    assert!(!harness.is_on_screen("cant-create-the-bot", cx));
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("bot-form", cx));
}

#[gpui::test]
fn with_no_bots_an_idea_fills_in_the_form(cx: &mut TestAppContext) {
    let harness = open(with_a_repo(vec![]), cx);
    assert!(harness.is_on_screen("no-bots-yet", cx));
    harness.click("idea-dependency-bumps", cx);
    let made = create(&harness, cx);
    assert_eq!(made["name"], "dependency-bumps");
    assert_eq!(made["trigger"], json!({"by": "cron", "cron": "0 9 * * 1"}));
    assert_eq!(made["place"], json!({"kind": "you", "repo": API_FOLDER}));
    harness.click("idea-morning-inbox", cx);
    assert!(harness.is_on_screen("hint-of-an-idea", cx));
    harness.click("cancel-the-bot", cx);
    harness.click("write-a-goal", cx);
    assert!(harness.is_on_screen("bot-form", cx));
}
