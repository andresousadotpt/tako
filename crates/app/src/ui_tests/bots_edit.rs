use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::Harness;
use super::bots_page::{changed, last, open, watcher, with_bots};
use super::buttons::press;
use crate::bots_page::samples::{list, with, with_fields};

fn settings_from(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = open(takod, cx);
    let window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_resize(size(px(1440.), px(1600.)));
    cx.run_until_parked();
    harness.click("tab-settings", cx);
    harness
}

fn settings_of(bot: Value, cx: &mut TestAppContext) -> Harness {
    settings_from(with_bots(vec![bot]), cx)
}

fn write(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    press(harness, "cmd-a", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn saved(harness: &Harness) -> (Value, Value) {
    let sent = last(harness, method::BOT_SAVE);
    (sent["hash"].clone(), sent["change"].clone())
}

fn saves(harness: &Harness) -> usize {
    harness.calls_to(method::BOT_SAVE)
}

fn with_rules(changes: Value) -> Value {
    let rules = json!({"permissions": {
        "allow": ["run(npm test *)"], "ask": [], "deny": ["run(git push *)"],
    }});
    with_fields(with_fields(watcher(), rules), changes)
}

#[gpui::test]
fn a_new_goal_is_saved_and_its_row_closes(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.click("edit-the-goal", cx);
    write(&harness, "Watch my PRs and fix CI.", cx);
    harness.click("save-the-goal", cx);
    assert_eq!(
        saved(&harness),
        (
            json!("one"),
            json!({"field": "goal", "value": "Watch my PRs and fix CI."})
        )
    );
    assert!(!harness.is_on_screen("text-of-the-goal", cx));
}

#[gpui::test]
fn a_goal_you_dont_want_stays_as_it_was(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    for leaves in ["escape", "click"] {
        harness.click("edit-the-goal", cx);
        write(&harness, "Something else.", cx);
        match leaves {
            "escape" => press(&harness, "escape", cx),
            _ => harness.click("keep-the-old-goal", cx),
        }
        assert!(!harness.is_on_screen("text-of-the-goal", cx), "{leaves}");
    }
    harness.click("edit-the-goal", cx);
    write(&harness, "  ", cx);
    harness.click("save-the-goal", cx);
    assert_eq!(saves(&harness), 0);
}

#[gpui::test]
fn a_goal_that_cant_be_saved_keeps_your_words(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.click("edit-the-goal", cx);
    write(&harness, "Watch my PRs.", cx);
    let newer = with_fields(watcher(), json!({"goal": "From an editor.", "hash": "two"}));
    harness.takod.set_reply(method::BOT_LIST, list(vec![newer]));
    harness.takod.fail_with(
        method::BOT_SAVE,
        RpcError::invalid_request("pr-watcher.md changed on disk."),
    );
    harness.click("save-the-goal", cx);
    assert!(harness.is_on_screen("cant-save-it", cx));
    harness
        .takod
        .set_reply(method::BOT_SAVE, json!({"hash": "three"}));
    harness.click("save-the-goal", cx);
    assert_eq!(
        saved(&harness),
        (
            json!("two"),
            json!({"field": "goal", "value": "Watch my PRs."})
        )
    );
}

#[gpui::test]
fn a_goal_you_write_was_read_before_the_file_changed(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.click("edit-the-goal", cx);
    write(&harness, "Watch my PRs.", cx);
    let newer = with_fields(watcher(), json!({"hash": "two"}));
    changed(&harness, vec![newer], cx);
    harness.click("save-the-goal", cx);
    assert_eq!(saved(&harness).0, "one");
}

#[gpui::test]
fn a_new_rule_goes_at_the_end_of_its_list(cx: &mut TestAppContext) {
    let harness = settings_of(with_rules(json!({})), cx);
    harness.click("write-a-rule", cx);
    write(&harness, "edit(src/**)", cx);
    harness.click("add-the-rule", cx);
    assert_eq!(
        saved(&harness).1["value"],
        json!({
            "allow": ["run(npm test *)", "edit(src/**)"], "ask": [], "deny": ["run(git push *)"],
        })
    );
    assert!(!harness.is_on_screen("text-of-the-rule", cx));
    harness.click("write-a-rule", cx);
    harness.click("new-rule-denies", cx);
    harness.click("text-of-the-rule", cx);
    write(&harness, "fetch(example.com)", cx);
    press(&harness, "enter", cx);
    assert_eq!(
        saved(&harness).1["value"]["deny"],
        json!(["run(git push *)", "fetch(example.com)"])
    );
}

#[gpui::test]
fn a_rule_that_tako_cant_read_isnt_added(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.click("write-a-rule", cx);
    assert!(!harness.is_on_screen("cant-read-the-rule", cx));
    write(&harness, "run npm test", cx);
    assert!(harness.is_on_screen("cant-read-the-rule", cx));
    harness.click("add-the-rule", cx);
    press(&harness, "enter", cx);
    assert_eq!(saves(&harness), 0);
    harness.click("text-of-the-rule", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("text-of-the-rule", cx));
}

#[gpui::test]
fn what_takod_says_about_a_rule_shows_under_it(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.takod.fail_with(
        method::BOT_SAVE,
        RpcError::invalid_request("mcp needs a server and a tool."),
    );
    harness.click("write-a-rule", cx);
    write(&harness, "mcp(linear)", cx);
    harness.click("add-the-rule", cx);
    assert!(harness.is_on_screen("cant-save-it", cx));
    assert!(harness.is_on_screen("text-of-the-rule", cx));
}

#[gpui::test]
fn what_starts_a_bot_opens_with_what_it_has(cx: &mut TestAppContext) {
    let weekly = json!({"trigger": {
        "by": "cron", "cron": "0 9 * * 1", "when": "Mondays at 09:00", "next": null,
    }});
    let harness = settings_of(with_fields(watcher(), weekly), cx);
    harness.click("change-what-starts-it", cx);
    assert!(harness.is_on_screen("what-starts-it", cx));
    harness.click("save-what-starts-it", cx);
    let (hash, change) = saved(&harness);
    assert_eq!(hash, "one");
    assert_eq!(change["field"], "trigger");
    assert_eq!(change["value"]["cron"], "0 9 * * 1");
    assert!(!harness.is_on_screen("what-starts-it", cx));
}

#[gpui::test]
fn what_starts_a_bot_can_stay_as_it_is(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.click("change-what-starts-it", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("what-starts-it", cx));
    harness.click("change-what-starts-it", cx);
    harness.click("start-it-as-before", cx);
    assert!(!harness.is_on_screen("what-starts-it", cx));
    assert_eq!(saves(&harness), 0);
}

#[gpui::test]
fn a_trigger_that_takod_refuses_says_why_in_the_dialog(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.takod.fail_with(
        method::BOT_SAVE,
        RpcError::invalid_request("pr-watcher.md changed on disk."),
    );
    harness.click("change-what-starts-it", cx);
    harness.click("starts-with-a-change", cx);
    harness.click("save-what-starts-it", cx);
    assert!(harness.is_on_screen("cant-save-what-starts-it", cx));
    assert!(harness.is_on_screen("what-starts-it", cx));
}

#[gpui::test]
fn a_bot_that_works_without_you_cant_read_strangers(cx: &mut TestAppContext) {
    let harness = settings_of(with_fields(watcher(), json!({"mode": "full_access"})), cx);
    harness.click("change-what-starts-it", cx);
    for starts in ["starts-from-github", "starts-with-a-change"] {
        harness.click(starts, cx);
        assert!(harness.is_on_screen("pick-a-mode-first", cx), "{starts}");
        harness.click("save-what-starts-it", cx);
    }
    assert_eq!(saves(&harness), 0);
    harness.click("starts-with-your-chat", cx);
    assert!(!harness.is_on_screen("pick-a-mode-first", cx));
    harness.click("save-what-starts-it", cx);
    assert_eq!(saves(&harness), 1);
}

#[gpui::test]
fn a_bot_that_goes_to_github_shows_the_steps(cx: &mut TestAppContext) {
    let harness = settings_of(watcher(), cx);
    harness.click("change-what-starts-it", cx);
    harness.click("starts-from-github", cx);
    let events = json!({"trigger": {"by": "webhook", "events": ["issues", "issue_comment"]}});
    let hooked = |has_secret: bool| {
        with(
            with_fields(watcher(), events.clone()),
            json!({"webhook": {
                "url": "http://127.0.0.1:47130/github/8f2c", "secret": "bot-webhook-8f2c",
                "has_secret": has_secret, "cant_listen": null, "reached": null,
            }}),
        )
    };
    harness
        .takod
        .set_reply(method::BOT_LIST, list(vec![hooked(false)]));
    harness.click("save-what-starts-it", cx);
    assert!(harness.is_on_screen("webhook-steps", cx));
    assert_eq!(harness.calls_to(method::SECRET_SET), 1);
    harness.click("close-the-steps", cx);
    changed(&harness, vec![hooked(true)], cx);
    harness.click("change-what-starts-it", cx);
    harness.click("save-what-starts-it", cx);
    assert!(harness.is_on_screen("webhook-steps", cx));
    assert_eq!(harness.calls_to(method::SECRET_SET), 1);
}
