use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::{Outcome, method};
use tako_testkit::FakeTakod;

use super::bots_page::{last, watcher, watcher_id, with_bots};
use super::{Harness, session};
use crate::pages::Page;
use crate::workspace::Selection;

const API: &str = "github.com/acme/api";

fn show(harness: &Harness, about: Value, cx: &mut TestAppContext) {
    let params = json!({ "about": about });
    harness.takod.ask_app(9, method::APP_SHOW, Some(params));
    cx.run_until_parked();
}

fn has_answered(harness: &Harness) -> bool {
    harness.takod.responses() == [(9, Outcome::Success(json!({})))]
}

#[gpui::test]
fn a_notification_about_a_bot_opens_that_bot(cx: &mut TestAppContext) {
    let other = crate::bots_page::samples::bot(Some(API), "fix-ci", "Fix CI.");
    let harness = Harness::start_with(cx, with_bots(vec![other, watcher()]), true);
    show(&harness, json!({ "bot": watcher_id()["bot"] }), cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Bots));
    assert!(has_answered(&harness));
    harness.click("start-the-bot", cx);
    assert_eq!(last(&harness, method::BOT_RUN), watcher_id());
}

#[gpui::test]
fn a_notification_about_a_bot_that_is_gone_opens_the_page(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, with_bots(vec![watcher()]), true);
    show(&harness, json!({"bot": {"repo": null, "name": "gone"}}), cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Bots));
    harness.click("start-the-bot", cx);
    assert_eq!(last(&harness, method::BOT_RUN), watcher_id());
}

#[gpui::test]
fn a_notification_about_a_schedule_opens_its_newest_run(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, super::schedules_page::a_failed_backup(), true);
    for name in ["backup", "gone"] {
        let schedule = json!({"repo": null, "name": name});
        show(&harness, json!({ "schedule": schedule }), cx);
        assert_eq!(harness.selection(cx), Selection::Page(Page::Schedules));
        assert_eq!(harness.is_on_screen("run-log", cx), name == "backup");
    }
}

#[gpui::test]
fn ask_an_agent_under_a_notification_asks_about_the_failed_run(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, super::schedules_page::a_failed_backup(), true);
    let backup = json!({"repo": null, "name": "backup"});
    let params = json!({"about": {"schedule": backup}, "button": "ask_an_agent"});
    harness.takod.ask_app(9, method::APP_SHOW, Some(params));
    cx.run_until_parked();
    let asked = last(&harness, method::ERROR_ASK);
    assert_eq!(
        asked["source"],
        json!({"kind": "schedule", "schedule": backup, "run": "two"})
    );
    assert_eq!(asked["shown"]["message"], "no space left, exit 1");
    assert_eq!(harness.calls_to(method::ERROR_ASK), 1);
}

#[gpui::test]
fn a_notification_about_practice_opens_practice(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    show(&harness, json!("practice"), cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Practice));
    assert!(has_answered(&harness));
}

#[gpui::test]
fn takod_hears_if_tako_is_in_front(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("1", "/Users/example/repos/api")]);
    let harness = Harness::start_with(cx, takod, true);
    let window = harness.window(cx);
    window
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    assert!(harness.takod.app_is_in_front());
    VisualTestContext::from_window(window.into(), cx).deactivate_window();
    cx.run_until_parked();
    assert!(!harness.takod.app_is_in_front());
    window
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(window.into(), "cmd-w");
    cx.run_until_parked();
    assert!(!harness.takod.app_is_in_front());
}
