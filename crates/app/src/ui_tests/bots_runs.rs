use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::{RpcError, method};

use super::Harness;
use super::bots_page::{changed, last, open, watcher, watcher_id, with_bots};
use super::buttons::press;
use crate::bots_page::samples::{run, with};

const TODAY: &str = "2026-12-18T09:02:00Z";

fn on_day(day: u32) -> String {
    format!("2026-12-{day:02}T09:02:00Z")
}

fn done(started: &str) -> Value {
    let ended = started.replace("09:02", "09:14");
    with(
        run("done", started),
        json!({"ended": ended, "report": "Fixed the flaky test."}),
    )
}

fn show(runs: &[Value], cx: &mut TestAppContext) -> Harness {
    let bot = with(watcher(), json!({"newest": runs.first()}));
    let takod = with_bots(vec![bot]);
    takod.set_reply(method::BOT_RUNS, json!({"runs": runs}));
    let harness = open(takod, cx);
    harness.click("tab-runs", cx);
    harness
}

#[gpui::test]
fn the_newest_run_is_open_and_a_click_opens_another(cx: &mut TestAppContext) {
    let stopped = with(run("stopped", &on_day(17)), json!({"ended": TODAY}));
    let harness = show(&[done(TODAY), stopped], cx);
    assert_eq!(last(&harness, method::BOT_RUNS), watcher_id());
    assert!(!harness.is_on_screen("bot-chat", cx));
    assert!(harness.is_on_screen("open-run", cx));
    harness.click("bot-run-0", cx);
    assert!(!harness.is_on_screen("open-run", cx));
    harness.click("bot-run-1", cx);
    assert!(harness.is_on_screen("open-run", cx));
}

#[gpui::test]
fn an_old_run_opens_in_the_chat_and_you_come_back_to_now(cx: &mut TestAppContext) {
    let refusals = json!([{"what": "npm publish", "allowed_by": ["run(npm publish)"]}]);
    let old = with(done(&on_day(14)), json!({"refusals": refusals}));
    let harness = show(&[done(TODAY), old], cx);
    harness.click("bot-run-1", cx);
    harness.click("open-the-chat", cx);
    assert!(harness.is_on_screen("old-run", cx));
    assert!(harness.is_on_screen("bot-report", cx));
    assert!(harness.is_on_screen("what-tako-blocked", cx));
    assert!(!harness.is_on_screen("allow-and-run", cx));
    assert!(!harness.is_on_screen("goal-card", cx));
    assert!(!harness.is_on_screen("composer", cx));
    assert_eq!(
        last(&harness, method::SESSION_GET),
        json!({"session": format!("run-{}", on_day(14))})
    );
    harness.click("back-to-now", cx);
    assert!(!harness.is_on_screen("old-run", cx));
    assert!(harness.is_on_screen("goal-card", cx));
    assert!(harness.is_on_screen("composer", cx));
}

#[gpui::test]
fn the_newest_run_opens_in_the_chat_as_it_is(cx: &mut TestAppContext) {
    let harness = show(&[done(TODAY)], cx);
    harness.click("open-the-chat", cx);
    assert!(!harness.is_on_screen("old-run", cx));
    assert!(harness.is_on_screen("composer", cx));
}

#[gpui::test]
fn seven_runs_show_until_you_ask_for_all(cx: &mut TestAppContext) {
    let runs: Vec<Value> = (1..=9).rev().map(|day| done(&on_day(day))).collect();
    let harness = show(&runs, cx);
    assert!(harness.is_on_screen("bot-run-6", cx));
    assert!(!harness.is_on_screen("bot-run-7", cx));
    harness.click("show-all-runs", cx);
    assert!(!harness.is_on_screen("show-all-runs", cx));
    assert!(harness.is_on_screen("bot-run-8", cx));
}

#[gpui::test]
fn a_bot_with_no_runs_says_when_the_first_one_comes(cx: &mut TestAppContext) {
    let harness = show(&[], cx);
    assert!(harness.is_on_screen("no-runs-yet", cx));
    let newest = with(run("working", TODAY), json!({}));
    harness
        .takod
        .set_reply(method::BOT_RUNS, json!({"runs": [newest]}));
    changed(
        &harness,
        vec![with(watcher(), json!({"newest": newest}))],
        cx,
    );
    assert!(!harness.is_on_screen("no-runs-yet", cx));
    assert!(harness.is_on_screen("bot-run-0", cx));
    assert!(!harness.is_on_screen("open-run", cx));
}

#[gpui::test]
fn runs_that_takod_cant_list_say_why(cx: &mut TestAppContext) {
    let takod = with_bots(vec![watcher()]);
    takod.fail_with(method::BOT_RUNS, RpcError::internal("no answer"));
    let harness = open(takod, cx);
    harness.click("tab-runs", cx);
    assert!(harness.is_on_screen("cant-list-the-runs", cx));
    assert!(!harness.is_on_screen("no-runs-yet", cx));
}

#[gpui::test]
fn a_run_opens_its_pull_request(cx: &mut TestAppContext) {
    let address = "https://github.com/acme/api/pull/433";
    let work = json!({
        "folder": "/worktrees/pr-watcher", "branch": "tako/pr-watcher", "commit": null,
        "changes": null, "pull_request": address, "pull_request_ended": null,
    });
    let harness = show(&[with(done(TODAY), json!({"work": work}))], cx);
    harness.click("open-its-pull-request", cx);
    assert_eq!(cx.opened_url().as_deref(), Some(address));
}

#[gpui::test]
fn a_narrow_window_has_the_tabs_in_a_menu(cx: &mut TestAppContext) {
    let harness = open(with_bots(vec![watcher()]), cx);
    let window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.simulate_resize(size(px(760.), px(700.)));
    cx.run_until_parked();
    harness.click("bot-pr-watcher", cx);
    assert!(!harness.is_on_screen("tab-runs", cx));
    harness.click("bot-tabs", cx);
    press(&harness, "down down enter", cx);
    assert!(harness.is_on_screen("bot-runs", cx));
    assert!(!harness.is_on_screen("bot-menu", cx));
}
