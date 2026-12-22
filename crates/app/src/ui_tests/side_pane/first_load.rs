use tako_protocol::types::SessionId;

use super::unlisted::{FAILED, LOADING, assert_on_screen, cant_list, changed_file};
use super::*;

const FILE: &str = "file-/w/api/a.ts";

fn no_answer_yet() -> Arc<FakeTakod> {
    let takod = takod_with(&[]);
    takod.set_diff(Path::new(API), "a.ts", diff(2, 1));
    takod.close_on(method::WORKTREE_WATCH);
    takod
}

fn lose_takod(harness: &Harness, cx: &mut TestAppContext) {
    harness.set_reachable(false);
    harness.takod.close();
    cx.run_until_parked();
}

fn takod_is_back(harness: &Harness, cx: &mut TestAppContext) {
    harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
}

#[gpui::test]
fn both_tabs_say_that_the_changes_load(cx: &mut TestAppContext) {
    let harness = open(no_answer_yet(), cx);
    assert_on_screen(&harness, &[LOADING], cx);
    harness.click("files-tab", cx);
    assert_on_screen(&harness, &[LOADING], cx);
    harness.click("terminal-tab-button", cx);
    assert_on_screen(&harness, &[], cx);
}

#[gpui::test]
fn a_connection_lost_during_the_first_load_keeps_loading(cx: &mut TestAppContext) {
    let harness = open(no_answer_yet(), cx);
    lose_takod(&harness, cx);
    assert_on_screen(&harness, &[LOADING], cx);
    harness
        .takod
        .set_reply(method::WORKTREE_WATCH, changed_file());
    takod_is_back(&harness, cx);
    assert_on_screen(&harness, &[], cx);
    assert!(harness.is_on_screen(FILE, cx));
}

#[gpui::test]
fn a_loaded_diff_stays_while_it_loads_again(cx: &mut TestAppContext) {
    let takod = no_answer_yet();
    takod.set_reply(method::WORKTREE_WATCH, changed_file());
    let harness = open(takod, cx);
    lose_takod(&harness, cx);
    harness.takod.close_on(method::WORKTREE_WATCH);
    takod_is_back(&harness, cx);
    assert_eq!(harness.calls_to(method::WORKTREE_WATCH), 2);
    assert_on_screen(&harness, &[], cx);
    assert!(harness.is_on_screen(FILE, cx));
}

#[gpui::test]
fn no_changes_stay_while_the_list_loads_again(cx: &mut TestAppContext) {
    let harness = open(takod_with(&[]), cx);
    assert_on_screen(&harness, &["no-changes"], cx);
    lose_takod(&harness, cx);
    harness.takod.close_on(method::WORKTREE_WATCH);
    takod_is_back(&harness, cx);
    assert_eq!(harness.calls_to(method::WORKTREE_WATCH), 2);
    assert_on_screen(&harness, &["no-changes"], cx);
}

#[gpui::test]
fn an_error_makes_room_for_loading_when_takod_is_back(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    lose_takod(&harness, cx);
    assert_on_screen(&harness, &[FAILED], cx);
    harness.takod.close_on(method::WORKTREE_WATCH);
    takod_is_back(&harness, cx);
    assert_on_screen(&harness, &[LOADING], cx);
}

#[gpui::test]
fn a_session_you_come_back_to_shows_its_diff_at_once(cx: &mut TestAppContext) {
    let takod = no_answer_yet();
    takod.set_reply(method::WORKTREE_WATCH, changed_file());
    let harness = open(takod, cx);
    harness.takod.close_on(method::WORKTREE_WATCH);
    let story = story(&harness, cx);
    for session in ["web", "api"] {
        story.update(cx, |story, cx| {
            story.show(Some(SessionId(session.to_string())), cx);
        });
        cx.run_until_parked();
        let is_loading = session == "web";
        assert_eq!(harness.is_on_screen(LOADING, cx), is_loading);
    }
    assert!(harness.is_on_screen(FILE, cx));
}

#[gpui::test]
fn the_new_session_page_loads_no_changes(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, no_answer_yet(), true);
    harness.click("new-session", cx);
    assert_on_screen(&harness, &[], cx);
    assert!(!harness.is_on_screen("side-pane", cx));
}
