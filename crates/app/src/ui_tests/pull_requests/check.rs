use super::*;

fn checks(harness: &Harness) -> usize {
    harness.takod.sent(method::PULL_REQUEST_CHECK_SUMMARY).len()
}

fn text(harness: &Harness, cx: &mut TestAppContext) -> String {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            view.summary().read(cx).text(cx)
        })
        .unwrap()
}

fn last_summary_sent(harness: &Harness) -> String {
    let sent = edits(harness);
    sent.last().unwrap()["text"].as_str().unwrap().to_string()
}

#[gpui::test]
fn check_saves_what_you_typed_first(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    assert!(!harness.is_on_screen("summary-check", cx));
    harness.click("pr-summary-box", cx);
    type_text(&harness, "Retry", cx);
    harness.click("check-summary", cx);
    assert_eq!(last_summary_sent(&harness), "Retry");
    assert_eq!(checks(&harness), 1);
    assert!(!harness.is_on_screen("check-summary", cx));
    harness.click("stop-check", cx);
    assert_eq!(harness.takod.sent(method::PULL_REQUEST_STOP_CHECK).len(), 1);
    assert!(harness.is_on_screen("check-summary", cx));
}

#[gpui::test]
fn no_check_starts_when_the_summary_cant_be_saved(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    harness.click("pr-summary-box", cx);
    type_text(&harness, "Retry", cx);
    let error = RpcError::internal("The disk is full.");
    harness.takod.fail_with(method::PULL_REQUEST_EDIT, error);
    harness.click("check-summary", cx);
    assert_eq!(checks(&harness), 0);
    assert!(trouble(&harness, cx).is_some());
}

#[gpui::test]
fn fix_and_add_change_the_summary(cx: &mut TestAppContext) {
    let harness = open(check_found_something(), cx);
    harness.click("pr-summary-box", cx);
    assert!(harness.is_on_screen("finding-2", cx));
    assert!(!harness.is_on_screen("check-summary", cx));
    harness.click("take-finding-0", cx);
    let fixed = text(&harness, cx);
    assert!(fixed.contains("\nA failed push() retries up to 3 times.\n"));
    assert!(harness.is_on_screen("check-summary", cx));
    assert!(!harness.is_on_screen("finding-2", cx));
    harness.click("take-finding-0", cx);
    let added = text(&harness, cx);
    assert_eq!(
        added,
        format!("{fixed}\napi reads an Idempotency-Key header.")
    );
    assert!(!harness.is_on_screen("finding-1", cx));
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(last_summary_sent(&harness), added);
}

#[gpui::test]
fn undo_takes_a_fix_back(cx: &mut TestAppContext) {
    let harness = open(check_found_something(), cx);
    let before = text(&harness, cx);
    harness.click("take-finding-0", cx);
    assert_ne!(text(&harness, cx), before);
    harness.click("pr-summary-box", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-z");
    cx.run_until_parked();
    assert_eq!(text(&harness, cx), before);
    assert!(harness.is_on_screen("finding-2", cx));
}

#[gpui::test]
fn an_agent_with_no_read_only_mode_starts_no_check(cx: &mut TestAppContext) {
    let harness = open(agent_cant_check(), cx);
    harness.click("check-summary", cx);
    assert_eq!(checks(&harness), 0);
}

#[gpui::test]
fn the_reason_shows_under_the_merge_order(cx: &mut TestAppContext) {
    let mut state = check_found_something();
    let harness = open(state.clone(), cx);
    assert!(harness.is_on_screen("merge-reason", cx));
    state.draft.order_reason = None;
    state.draft.revision += 1;
    hear(&harness, &state, cx);
    assert!(!harness.is_on_screen("merge-reason", cx));
}
