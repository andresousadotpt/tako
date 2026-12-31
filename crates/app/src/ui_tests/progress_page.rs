mod clear_one;

use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::{Harness, session};
use crate::pages::Page;
use crate::workspace::Selection;

const API: &str = "github.com/acme/api";

fn month() -> Value {
    json!({
        "first_day": "2026-12-01",
        "shipped": {"pull_requests": 14, "repos": 4},
        "predictions": {
            "this_month": {"answers": 26, "percent": 62},
            "last_month": {"answers": 25, "percent": 48},
        },
        "concepts": {"proven": 9, "new": 3},
        "practice": {"items": 41, "most": "while_arms_worked"},
        "learning_took": {"seconds_in_tasks": 6000, "seconds_in_practice": 7800},
        "pet": {
            "mastered": 1, "tentacles": [{"concept": "retries", "check_is_due": false}],
            "next": {"concept": "dead letters", "levels_to_go": 2},
        },
    })
}

fn black_box(path: &str, day: usize) -> Value {
    json!({
        "repo": API, "path": path, "times": 3, "since": format!("2026-12-{day:02}T10:00:00Z"),
        "session": null, "learning_off": false,
    })
}

fn ledger(paths: &[&str]) -> Value {
    let boxes = paths.iter().enumerate();
    let boxes: Vec<Value> = boxes
        .map(|(place, path)| black_box(path, place + 1))
        .collect();
    json!({"black_boxes": boxes, "skipped": []})
}

fn takod_with(paths: &[&str]) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("s1", "/Users/example/repos/api")]);
    takod.set_reply(method::PROGRESS_MONTH, month());
    takod.set_reply(method::LEARNER_DEBT, ledger(paths));
    takod
}

fn refused() -> RpcError {
    RpcError::new(code::INTERNAL_ERROR, "Permission denied")
}

fn open(paths: &[&str], cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod_with(paths), true);
    harness.click("page-progress", cx);
    harness
}

fn learned(harness: &Harness, cx: &mut TestAppContext) {
    let changed = json!({"repos": [API], "concepts": []});
    harness
        .takod
        .notify_app(method::LEARNER_CHANGED, Some(changed));
    cx.run_until_parked();
}

#[gpui::test]
fn you_open_the_page_from_the_footer(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, takod_with(&["merge.ts"]), true);
    assert_eq!(harness.calls_to(method::PROGRESS_MONTH), 0);
    harness.click("page-progress", cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Progress));
    assert_eq!(harness.calls_to(method::PROGRESS_MONTH), 1);
    assert_eq!(harness.calls_to(method::LEARNER_DEBT), 1);
    for part in ["number-shipped", "ledger-row-0", "clear-one", "your-tako"] {
        assert!(harness.is_on_screen(part, cx), "{part}");
    }
}

#[gpui::test]
fn the_gear_next_to_it_still_opens_settings(cx: &mut TestAppContext) {
    let harness = open(&[], cx);
    harness.click("open-settings", cx);
    assert_eq!(harness.selection(cx), Selection::Settings);
}

#[gpui::test]
fn an_empty_ledger_has_no_start(cx: &mut TestAppContext) {
    let harness = open(&[], cx);
    assert!(harness.is_on_screen("nothing-waits", cx));
    assert!(!harness.is_on_screen("clear-one", cx));
}

#[gpui::test]
fn a_long_ledger_shows_the_4_oldest_until_you_ask_for_all(cx: &mut TestAppContext) {
    let harness = open(&["a", "b", "c", "d", "e", "f"], cx);
    let window = harness.window(cx).into();
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(1_440.), px(900.)));
    assert!(harness.is_on_screen("ledger-row-3", cx));
    assert!(!harness.is_on_screen("ledger-row-4", cx));
    harness.click("show-every-row", cx);
    assert!(harness.is_on_screen("ledger-row-5", cx));
    assert!(!harness.is_on_screen("show-every-row", cx));
}

#[gpui::test]
fn a_cleared_row_stays_until_you_leave_the_page(cx: &mut TestAppContext) {
    let harness = open(&["merge.ts", "dns.ts"], cx);
    harness
        .takod
        .set_reply(method::LEARNER_DEBT, ledger(&["merge.ts"]));
    learned(&harness, cx);
    assert!(harness.is_on_screen("ledger-row-1", cx));
    harness.click("page-notes", cx);
    harness.click("page-progress", cx);
    assert!(harness.is_on_screen("ledger-row-0", cx));
    assert!(!harness.is_on_screen("ledger-row-1", cx));
}

#[gpui::test]
fn each_part_fails_on_its_own_and_tries_again(cx: &mut TestAppContext) {
    let takod = takod_with(&["merge.ts"]);
    takod.fail_with(method::PROGRESS_MONTH, refused());
    let harness = Harness::start_with(cx, takod, true);
    harness.click("page-progress", cx);
    assert!(harness.is_on_screen("cant-count", cx));
    assert!(harness.is_on_screen("ledger-row-0", cx));
    harness.takod.set_reply(method::PROGRESS_MONTH, month());
    harness.click("count-again", cx);
    assert!(harness.is_on_screen("number-shipped", cx));
    harness.takod.fail_with(method::LEARNER_DEBT, refused());
    learned(&harness, cx);
    assert!(harness.is_on_screen("cant-read-the-ledger", cx));
    assert!(harness.is_on_screen("number-shipped", cx));
    harness
        .takod
        .set_reply(method::LEARNER_DEBT, ledger(&["merge.ts"]));
    harness.click("list-again", cx);
    assert!(harness.is_on_screen("ledger-row-0", cx));
}

#[gpui::test]
fn a_closed_page_asks_for_nothing(cx: &mut TestAppContext) {
    let harness = open(&["merge.ts"], cx);
    harness.click("page-notes", cx);
    let before = harness.calls_to(method::PROGRESS_MONTH);
    learned(&harness, cx);
    assert_eq!(harness.calls_to(method::PROGRESS_MONTH), before);
}
