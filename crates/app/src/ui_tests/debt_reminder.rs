use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::task::{LoopRunState, Task};
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, code, method};
use tako_testkit::{FakeTakod, LoopMoment, sample_loop};

use super::plan::{open, press, send_task, takod_with};
use super::{Harness, listed_arm, session, type_in_composer};
use crate::pages::Page;
use crate::workspace::Selection;

const FOLDER: &str = "/Users/example/repos/api";
const REMINDER: &str = "debt-reminder";

fn reminder(items: u32) -> Value {
    json!({"reminder": {"items": items, "oldest": {
        "debt": "one", "question": "guess", "at": "2026-12-20T10:00:00Z",
        "repo": "github.com/acme/api", "files": ["src/cache.ts"], "concepts": [],
        "session": "earlier", "how": "peeked",
    }}})
}

fn done(learning_seconds: u32) -> Task {
    let mut task = sample_loop(LoopMoment::Running);
    task.compares.clear();
    task.guess = None;
    let run = task.run.as_mut().unwrap();
    run.state = LoopRunState::Done;
    (run.took_seconds, run.flash_round_seconds) = (Some(720), learning_seconds);
    task
}

fn owing(task: &Task) -> Arc<FakeTakod> {
    let arms = vec![listed_arm("writer-1", "claude-code", false)];
    let takod = takod_with(task, arms);
    takod.set_reply(method::LEARNER_REMINDER, reminder(3));
    takod
}

fn reminded(cx: &mut TestAppContext) -> Harness {
    let harness = open(owing(&done(40)), cx);
    assert!(harness.is_on_screen(REMINDER, cx));
    harness
}

fn sent(harness: &Harness, method: &str) -> usize {
    harness.takod.sent(method).len()
}

fn set_in_front(harness: &Harness, is_in_front: bool, cx: &mut TestAppContext) {
    let window = harness.window(cx).into();
    let mut window = VisualTestContext::from_window(window, cx);
    if is_in_front {
        window.update(|window, _| window.activate_window());
    } else {
        window.deactivate_window();
    }
    window.run_until_parked();
}

#[gpui::test]
fn it_shows_under_how_long_learning_took_and_counts_as_shown(cx: &mut TestAppContext) {
    let harness = reminded(cx);
    assert!(harness.is_on_screen("learning-took", cx));
    let shown = [json!({"session": "retry"})];
    assert_eq!(harness.takod.sent(method::LEARNER_REMINDED), shown);
}

#[gpui::test]
fn it_shows_when_no_question_took_time(cx: &mut TestAppContext) {
    let harness = open(owing(&done(0)), cx);
    assert!(harness.is_on_screen(REMINDER, cx));
    assert!(!harness.is_on_screen("learning-took", cx));
}

#[gpui::test]
fn it_waits_until_the_loop_is_done(cx: &mut TestAppContext) {
    let harness = open(owing(&sample_loop(LoopMoment::Running)), cx);
    assert_eq!(sent(&harness, method::LEARNER_REMINDER), 0);
    send_task(&harness, &done(40), cx);
    assert!(harness.is_on_screen(REMINDER, cx));
}

#[gpui::test]
fn it_waits_until_you_close_the_compare(cx: &mut TestAppContext) {
    let mut open_compare = done(40);
    open_compare.compares = tako_testkit::sample_task("compare-open").compares;
    let harness = open(owing(&open_compare), cx);
    assert!(!harness.is_on_screen(REMINDER, cx));
    assert_eq!(sent(&harness, method::LEARNER_REMINDER), 0);
}

#[gpui::test]
fn with_no_debt_nothing_shows(cx: &mut TestAppContext) {
    let takod = owing(&done(40));
    takod.set_reply(method::LEARNER_REMINDER, json!({"reminder": null}));
    let harness = open(takod, cx);
    assert!(!harness.is_on_screen(REMINDER, cx));
    assert_eq!(sent(&harness, method::LEARNER_REMINDED), 0);
}

#[gpui::test]
fn a_window_behind_another_one_shows_you_nothing(cx: &mut TestAppContext) {
    let harness = open(owing(&sample_loop(LoopMoment::Running)), cx);
    set_in_front(&harness, false, cx);
    send_task(&harness, &done(40), cx);
    assert!(harness.is_on_screen(REMINDER, cx));
    assert_eq!(sent(&harness, method::LEARNER_REMINDED), 0);
    set_in_front(&harness, true, cx);
    assert_eq!(sent(&harness, method::LEARNER_REMINDED), 1);
}

#[gpui::test]
fn it_goes_with_your_next_prompt_and_stays_away(cx: &mut TestAppContext) {
    let harness = reminded(cx);
    type_in_composer(&harness, "Now add a test", cx);
    assert!(harness.is_on_screen(REMINDER, cx));
    press(&harness, "enter", cx);
    assert!(!harness.is_on_screen(REMINDER, cx));
    let mut next = done(40);
    next.task.0 = "next".to_string();
    send_task(&harness, &next, cx);
    assert!(!harness.is_on_screen(REMINDER, cx));
}

#[gpui::test]
fn it_goes_when_you_leave_the_session_also_when_takod_cant_save_it(cx: &mut TestAppContext) {
    let takod = owing(&done(40));
    let error = RpcError::new(code::INTERNAL_ERROR, "No space left on device");
    takod.fail_with(method::LEARNER_REMINDED, error);
    let harness = open(takod, cx);
    assert!(harness.is_on_screen(REMINDER, cx));
    harness.click("new-session", cx);
    harness.click("session-retry", cx);
    assert!(harness.is_on_screen("learning-took", cx));
    assert!(!harness.is_on_screen(REMINDER, cx));
}

#[gpui::test]
fn start_opens_the_code_of_the_oldest_skip(cx: &mut TestAppContext) {
    let repo = tempfile::tempdir().unwrap();
    std::fs::create_dir(repo.path().join("src")).unwrap();
    std::fs::write(repo.path().join("src/cache.ts"), "keep(answer)\n").unwrap();
    let folder = repo.path().to_str().unwrap();
    let takod = owing(&done(40));
    takod.set_sessions(vec![session("retry", FOLDER), session("earlier", folder)]);
    let listed = json!([{"repo": "github.com/acme/api", "folders": [folder]}]);
    takod.set_reply(method::REPO_LIST, json!({"repos": listed}));
    let harness = open(takod, cx);
    harness.click("start-from-the-thread", cx);
    cx.run_until_parked();
    let earlier = Selection::Session(SessionId("earlier".to_string()));
    assert_eq!(harness.selection(cx), earlier);
    assert!(harness.is_on_screen("clear-card", cx));
}

#[gpui::test]
fn start_on_code_that_is_gone_shows_the_ledger(cx: &mut TestAppContext) {
    let harness = reminded(cx);
    harness.click("start-from-the-thread", cx);
    cx.run_until_parked();
    let progress = Selection::Page(Page::Progress);
    assert_eq!(harness.selection(cx), progress);
}
