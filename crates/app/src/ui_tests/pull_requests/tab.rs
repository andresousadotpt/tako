use super::*;
use crate::side_pane::Tab;

const API_ROW: &str = "pull-request-github.com/acme/api";

fn open_tab(state: PullRequests, cx: &mut TestAppContext) -> Harness {
    let harness = open(state, cx);
    harness.click("pull-requests-tab", cx);
    assert!(harness.is_on_screen("pull-requests", cx));
    harness
}

#[gpui::test]
fn the_tab_comes_with_the_first_pr(cx: &mut TestAppContext) {
    let harness = open(sample(), cx);
    assert!(!harness.is_on_screen("pull-requests-tab", cx));
    let mut opened = all_open();
    opened.draft.revision += 1;
    hear(&harness, &opened, cx);
    assert!(harness.is_on_screen("pull-requests-tab", cx));
}

#[gpui::test]
fn a_click_opens_the_pr_or_the_check_that_failed(cx: &mut TestAppContext) {
    let harness = open_tab(checks_fail(), cx);
    harness.click(API_ROW, cx);
    let pull_request = all_open().pull_requests[API].url.clone();
    assert_eq!(cx.opened_url(), Some(pull_request));
    harness.click("failed-check-0", cx);
    assert_eq!(cx.opened_url().as_deref(), Some(FAILED_RUN));
}

#[gpui::test]
fn the_tab_stays_open_while_its_prs_change(cx: &mut TestAppContext) {
    let harness = open_tab(checks_pass_and_run(), cx);
    let mut merged = two_merged_and_one_closed();
    merged.draft.revision += 1;
    hear(&harness, &merged, cx);
    assert!(harness.is_on_screen(API_ROW, cx));
    harness
        .window(cx)
        .update(cx, |workspace, _, cx| {
            let pane = workspace.session_view().read(cx).side_pane().clone();
            pane.update(cx, |pane, cx| pane.pick(Tab::Story, cx));
        })
        .unwrap();
    cx.run_until_parked();
    assert!(!harness.is_on_screen("pull-requests", cx));
}
