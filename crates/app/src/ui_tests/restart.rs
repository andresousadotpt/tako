use std::sync::Arc;
use std::sync::atomic::Ordering;

use gpui::TestAppContext;
use tako_protocol::method;
use tako_testkit::FakeTakod;

use super::{Harness, mismatch, shell_status};
use crate::link_state::LinkState;
use crate::shell;

fn asked(cx: &mut TestAppContext) -> Harness {
    let takod: Arc<FakeTakod> = FakeTakod::new();
    takod.fail_hello_with(mismatch(0));
    takod.set_status(shell_status());
    let harness = Harness::start_with(cx, takod, true);
    assert!(harness.is_on_screen("restart-question", cx));
    assert!(!cx.has_pending_prompt());
    harness
}

fn press(harness: &Harness, keys: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), keys);
    cx.run_until_parked();
}

#[gpui::test]
fn not_now_keeps_the_shells_until_you_restart(cx: &mut TestAppContext) {
    let harness = asked(cx);
    harness.click("restart-not-now", cx);
    assert!(!harness.is_on_screen("restart-question", cx));
    assert_eq!(harness.state(cx), LinkState::RestartPostponed);
    assert_eq!(harness.calls_to(method::QUIT_WHEN_IDLE), 0);

    harness.click("banner-action", cx);
    assert_eq!(harness.calls_to(method::QUIT_WHEN_IDLE), 1);
}

#[gpui::test]
fn escape_means_not_now(cx: &mut TestAppContext) {
    let harness = asked(cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("restart-question", cx));
    assert_eq!(harness.state(cx), LinkState::RestartPostponed);
    assert_eq!(harness.calls_to(method::QUIT_WHEN_IDLE), 0);
}

#[gpui::test]
fn restart_restarts_takod(cx: &mut TestAppContext) {
    let harness = asked(cx);
    harness.click("restart-now", cx);
    assert!(!harness.is_on_screen("restart-question", cx));
    assert_eq!(harness.calls_to(method::QUIT_WHEN_IDLE), 1);

    harness.takod.close();
    cx.run_until_parked();
    assert_eq!(harness.connector.starts.load(Ordering::SeqCst), 0);
    assert_eq!(harness.calls_to(method::HELLO), 2);
}

#[gpui::test]
fn the_question_waits_for_its_answer(cx: &mut TestAppContext) {
    let harness = asked(cx);
    press(&harness, "cmd-k", cx);
    assert!(!harness.is_on_screen("palette-overlay", cx));

    press(&harness, "cmd-w", cx);
    assert!(cx.update(|cx| shell::window(cx)).is_none());
    cx.update(shell::show_window);
    cx.run_until_parked();
    assert!(harness.is_on_screen("restart-question", cx));
    assert_eq!(harness.calls_to(method::QUIT_WHEN_IDLE), 0);
}
