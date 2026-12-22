use std::path::PathBuf;

use tako_protocol::RpcError;
use tako_protocol::terminal::CantStartShellData;

use super::*;
use crate::labels;

#[gpui::test]
fn a_session_with_no_terminal_opens_one_in_its_folder(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[], cx);
    assert!(harness.is_on_screen("no-terminal", cx));
    harness.click("new-terminal", cx);
    let params = harness.takod.sent(method::TERMINAL_OPEN).pop().unwrap();
    assert_eq!(params["session"], "api");
    assert_eq!(params["start"]["folder"], API_FOLDER);
    wait_for_text(&harness, "api %", cx);
    assert!(!harness.is_on_screen("no-terminal", cx));
}

#[gpui::test]
fn a_shell_that_cant_start_says_why_and_asks_an_agent(cx: &mut TestAppContext) {
    let harness = open_with("", &[], cx);
    harness.takod.fail_with(
        method::TERMINAL_OPEN,
        RpcError::cant_start_shell(CantStartShellData {
            command: PathBuf::from("/opt/homebrew/bin/fish"),
            reason: "no such file".to_string(),
        }),
    );
    harness.click("new-terminal", cx);
    assert!(harness.is_on_screen("failed-start", cx));
    assert!(harness.is_on_screen("terminal-item-0", cx));
    harness.click("terminal-ask", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).pop().unwrap();
    assert_eq!(asked["source"]["kind"], "terminal");
    assert_eq!(asked["source"]["folder"], API_FOLDER);
    assert_eq!(asked["shown"]["output"], "");
}

#[gpui::test]
fn a_shell_that_failed_keeps_its_last_screen(cx: &mut TestAppContext) {
    let harness = open_with("oh no", &[terminal("1")], cx);
    wait_for_text(&harness, "oh no", cx);
    notify(&harness, &[ended("1", &json!({"code": 1}))], cx);
    harness.connector.close_shells();
    wait_for(&harness, "terminal-ended", cx);
    assert!(shown_text(&harness, cx).contains("oh no"));
    harness.click("terminal-close", cx);
    assert_eq!(harness.calls_to(method::TERMINAL_CLOSE), 1);
    assert!(harness.is_on_screen("no-terminal", cx));
}

#[gpui::test]
fn a_shell_that_ended_well_closes_by_itself(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    notify(&harness, &[ended("1", &json!({"code": 0}))], cx);
    assert_eq!(harness.calls_to(method::TERMINAL_CLOSE), 1);
    assert!(harness.is_on_screen("no-terminal", cx));
}

#[gpui::test]
fn a_lost_channel_opens_again_and_then_gives_up(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    harness
        .connector
        .refuses_terminals
        .store(true, Ordering::SeqCst);
    harness.connector.close_shells();
    wait_until("giving up", cx, |cx| {
        cx.executor().advance_clock(Duration::from_secs(1));
        harness.is_on_screen("terminal-lost", cx)
    });
    assert_eq!(harness.connector.attaches.load(Ordering::SeqCst), 4);
    harness
        .connector
        .refuses_terminals
        .store(false, Ordering::SeqCst);
    harness.click("terminal-try-again", cx);
    wait_for_text(&harness, "api %", cx);
    assert!(!harness.is_on_screen("terminal-lost", cx));
}

#[gpui::test]
fn after_a_crash_the_shells_show_as_ended(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    harness
        .takod
        .set_reply(method::TERMINAL_LIST, json!({"terminals": []}));
    harness.connector.close_shells();
    harness.takod.crash();
    wait_until("the crash", cx, |cx| {
        cx.executor().advance_clock(Duration::from_secs(1));
        harness.is_on_screen("terminal-crash", cx)
    });
    assert!(shown_text(&harness, cx).contains("api %"));
    assert!(harness.fits_the_window("terminal-crash", cx));
    harness.click("terminal-ask", cx);
    let asked = harness.takod.sent(method::ERROR_ASK).pop().unwrap();
    assert_eq!(asked["shown"]["message"], labels::takod_crashed(&[None]));
    harness.click("terminal-close", cx);
    assert!(harness.is_on_screen("no-terminal", cx));
    assert_eq!(harness.calls_to(method::TERMINAL_CLOSE), 0);
}

#[gpui::test]
fn when_takod_runs_no_more_terminals_it_says_so(cx: &mut TestAppContext) {
    let harness = open_with("api % ", &[], cx);
    harness
        .takod
        .fail_with(method::TERMINAL_OPEN, RpcError::too_many_terminals(50));
    harness.click("new-terminal", cx);
    assert!(harness.is_on_screen("terminal-notice", cx));
}
