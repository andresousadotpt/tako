use gpui::{TestAppContext, VisualTestContext, px};
use serde_json::{Value, json};
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::WRITES_IN_YOUR_FOLDER;
use tako_protocol::{code, method};

use super::failed_arm::{ARM, chip_state, failure, notify};
use super::{Harness, api_session, listed_arm, open_api_session, shown_mode};
use crate::parts::repo_badge::badge_code;
use crate::shell;

const COURSE: &str = "/Users/example/course";

fn arm_in_course() -> Value {
    let mut arm = listed_arm(ARM, "codex", true);
    arm["worktree"] = json!(null);
    arm["branch"] = json!(null);
    arm["your_folder"] = json!(COURSE);
    arm
}

fn cant_save() -> Value {
    let mut failed = failure("tako couldn't save a copy of course: No space left on device");
    failed["code"] = json!(code::CANT_SAVE_A_COPY);
    failed
}

fn only_reads(why: &str) -> Value {
    let mut session = api_session(vec![arm_in_course()]);
    session["mode"] = json!("read_only");
    session["only_reads"] = json!({"folder": COURSE, "why": why});
    session
}

#[gpui::test]
fn the_first_turn_that_writes_says_so_in_the_thread(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_course()], cx);
    assert!(!harness.is_on_screen("writes-in-your-folder", cx));
    let line = json!({"sessionUpdate": WRITES_IN_YOUR_FOLDER, "arm": ARM, "folder": COURSE});
    let update = json!({"arm": ARM, "update": line});
    notify(&harness, method::ARM_UPDATE, update, cx);
    assert!(harness.is_on_screen("writes-in-your-folder", cx));
}

#[gpui::test]
fn a_waiting_arm_names_the_arm_it_waits_for(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_course()], cx);
    let waits = |writer: Value| json!({"arm": ARM, "waits_for": writer});
    notify(&harness, method::ARM_WAITS, waits(json!("writer-1")), cx);
    assert!(harness.is_on_screen("waits-for-codex-1", cx));
    let state = chip_state(&harness, cx);
    assert_eq!(state.as_deref(), Some("Waits for writer-1"));
    notify(&harness, method::ARM_WAITS, waits(json!(null)), cx);
    assert!(!harness.is_on_screen("waits-for-codex-1", cx));
    assert_eq!(chip_state(&harness, cx).as_deref(), Some("Working"));
}

#[gpui::test]
fn while_an_arm_waits_a_line_under_the_chips_says_why(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_course()], cx);
    assert!(!harness.is_on_screen("who-waits", cx));
    let waits = |writer: Value| json!({"arm": ARM, "waits_for": writer});
    notify(&harness, method::ARM_WAITS, waits(json!("writer-1")), cx);
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let chips = window.debug_bounds("arm-chips").unwrap();
    let line = window.debug_bounds("who-waits").unwrap();
    assert_eq!(line.top() - chips.bottom(), px(14.));
    assert_eq!(line.left(), chips.left());
    notify(&harness, method::ARM_WAITS, waits(json!(null)), cx);
    assert!(!harness.is_on_screen("who-waits", cx));
}

#[gpui::test]
fn a_turn_that_ends_no_longer_waits(cx: &mut TestAppContext) {
    let mut arm = arm_in_course();
    arm["waits_for"] = json!("writer-1");
    let harness = open_api_session(vec![arm], cx);
    assert!(harness.is_on_screen("waits-for-codex-1", cx));
    let ended = json!({"arm": ARM, "stop_reason": "cancelled"});
    notify(&harness, method::ARM_TURN_ENDED, ended, cx);
    assert!(!harness.is_on_screen("waits-for-codex-1", cx));
}

#[gpui::test]
fn where_arms_only_read_the_thread_says_why_and_the_mode_is_locked(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_course()], cx);
    assert!(!harness.is_on_screen("only-reads", cx));
    let session = only_reads("holds_too_much");
    notify(&harness, method::SESSION_CHANGED, session, cx);
    assert!(harness.is_on_screen("only-reads", cx));
    assert_eq!(shown_mode(&harness, cx), Some(PermissionMode::ReadOnly));
    assert_eq!(offered_modes(&harness, cx), [PermissionMode::ReadOnly]);
}

#[gpui::test]
fn takos_own_folder_locks_the_mode_and_says_nothing_yet(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_course()], cx);
    let session = only_reads("holds_tako");
    notify(&harness, method::SESSION_CHANGED, session, cx);
    assert!(!harness.is_on_screen("only-reads", cx));
    assert_eq!(offered_modes(&harness, cx), [PermissionMode::ReadOnly]);
}

#[gpui::test]
fn a_turn_with_no_copy_offers_to_try_again(cx: &mut TestAppContext) {
    let mut arm = arm_in_course();
    arm["prompt_waits"] = json!(true);
    let harness = open_api_session(vec![arm], cx);
    notify(&harness, method::ARM_TURN_FAILED, cant_save(), cx);
    assert!(harness.is_on_screen("ask-an-agent", cx));
    harness.click("try-again", cx);
    assert_eq!(
        harness.takod.sent(method::ARM_START_AGAIN),
        [json!({"arm": ARM})]
    );
    assert!(!harness.is_on_screen("starting-again", cx));
}

#[gpui::test]
fn a_turn_that_ended_with_no_copy_has_nothing_to_try_again(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_course()], cx);
    notify(&harness, method::ARM_TURN_FAILED, cant_save(), cx);
    assert!(harness.is_on_screen("ask-an-agent", cx));
    assert!(!harness.is_on_screen("try-again", cx));
}

#[gpui::test]
fn a_plain_folder_isnt_listed_as_a_repo(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![arm_in_course()], cx);
    let repos = json!([{"repo": "folder/9f2c1e0", "folders": [COURSE]}]);
    let listed = json!({"repos": repos, "last_used": {}});
    harness.takod.set_reply(method::REPO_LIST, listed);
    let changed = only_reads("holds_too_much");
    notify(&harness, method::SESSION_CHANGED, changed, cx);
    cx.update(|cx| {
        shell::connection(cx).update(cx, |connection, cx| connection.list_repos(cx));
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert!(shell::connection(cx).read(cx).repos().is_empty());
        assert_eq!(badge_code("folder/9f2c1e0", cx), "CO");
    });
}

fn offered_modes(harness: &Harness, cx: &mut TestAppContext) -> Vec<PermissionMode> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).offered_modes()
        })
        .unwrap()
}
