use tako_app::worktrees::Listing;
use tako_protocol::code;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::worktree::GitFailedData;

use super::*;

const GIT_SAYS: &str = "fatal: unable to read tree 8f3c1a2e";
const TRY_AGAIN: &str = "changes-try-again";
const OUTPUT_BOX: &str = "changes-output-box";
const ASK: &str = "changes-ask-an-agent";
pub const FAILED: &str = "changes-failed";
pub const LOADING: &str = "changes-loading";

fn git_failed(output: &str) -> RpcError {
    RpcError::git_failed(GitFailedData {
        command: Some("git diff".to_string()),
        repo: Some(RepoId("github.com/acme/api".to_string())),
        exit: Some(128),
        output: output.to_string(),
    })
}

pub fn changed_file() -> Value {
    json!({"worktrees": [worktree(API, "reader", &[change("a.ts", 2)])]})
}

pub fn cant_list(cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(&[]);
    takod.set_diff(Path::new(API), "a.ts", diff(2, 1));
    takod.fail_with(method::WORKTREE_WATCH, git_failed(GIT_SAYS));
    open(takod, cx)
}

fn asked(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::ERROR_ASK)
}

pub fn assert_on_screen(harness: &Harness, shown: &[&'static str], cx: &mut TestAppContext) {
    for part in [FAILED, LOADING, "no-changes", "no-changed-files"] {
        let is_shown = harness.is_on_screen(part, cx);
        assert_eq!(is_shown, shown.contains(&part), "{part}");
    }
}

#[gpui::test]
fn both_tabs_say_that_the_changes_didnt_load(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    assert_on_screen(&harness, &[FAILED], cx);
    harness.click("files-tab", cx);
    assert_on_screen(&harness, &[FAILED], cx);
    assert_eq!(shown_file_count(&harness, cx), None);
    harness.click("terminal-tab-button", cx);
    assert_on_screen(&harness, &[], cx);
    harness.click("diff-tab", cx);
    assert_on_screen(&harness, &[FAILED], cx);
}

#[gpui::test]
fn try_again_loads_the_changes(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    harness
        .takod
        .set_reply(method::WORKTREE_WATCH, changed_file());
    harness.click(TRY_AGAIN, cx);
    assert_on_screen(&harness, &[], cx);
    assert!(harness.is_on_screen("file-/w/api/a.ts", cx));
    assert_eq!(shown_counts(&harness, cx), "+2 −1");
    assert_eq!(harness.calls_to(method::WORKTREE_WATCH), 2);
}

#[gpui::test]
fn two_tries_dont_run_at_once(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    harness.takod.close_on(method::WORKTREE_WATCH);
    let story = story(&harness, cx);
    story.update(cx, |story, cx| {
        story.list_again(cx);
        story.list_again(cx);
        assert_eq!(story.listing(), Some(&Listing::TryingAgain));
    });
    cx.run_until_parked();
    assert_on_screen(&harness, &[LOADING], cx);
    assert!(!harness.is_on_screen(TRY_AGAIN, cx));
    assert_eq!(harness.calls_to(method::WORKTREE_WATCH), 2);
}

#[gpui::test]
fn a_second_failure_shows_again(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    harness.takod.time_out_on(method::WORKTREE_WATCH);
    harness.click(TRY_AGAIN, cx);
    assert_on_screen(&harness, &[FAILED], cx);
    harness.click(ASK, cx);
    let sent = asked(&harness);
    assert_eq!(sent[0]["shown"]["message"], "takod didn't answer in time.");
    assert_eq!(sent[0]["shown"]["output"], "");
    assert_eq!(
        sent[0]["source"],
        json!({"kind": "changes", "session": "api", "repo": null})
    );
}

#[gpui::test]
fn ask_an_agent_sends_the_repo_and_what_git_says(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    harness.click(ASK, cx);
    let sent = asked(&harness);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["source"],
        json!({"kind": "changes", "session": "api", "repo": "github.com/acme/api"})
    );
    assert_eq!(sent[0]["shown"]["message"], "git failed in api.");
    assert_eq!(sent[0]["shown"]["output"], GIT_SAYS);
}

#[gpui::test]
fn an_error_with_no_repo_goes_to_the_agent_as_output(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    harness.takod.fail_with(
        method::WORKTREE_WATCH,
        RpcError::new(code::INTERNAL_ERROR, "The disk is full."),
    );
    harness.click(TRY_AGAIN, cx);
    harness.click(ASK, cx);
    let sent = asked(&harness);
    assert_eq!(
        sent[0]["shown"]["message"],
        "tako couldn't load the changes"
    );
    assert_eq!(sent[0]["shown"]["output"], "The disk is full.");
}

#[gpui::test]
fn an_ask_that_fails_says_why_until_you_try_again(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    harness.takod.fail_with(
        method::ERROR_ASK,
        RpcError::new(code::INTERNAL_ERROR, "The disk is full."),
    );
    harness.click(ASK, cx);
    assert!(harness.is_on_screen("changes-ask-error", cx));
    harness.click(TRY_AGAIN, cx);
    assert_on_screen(&harness, &[FAILED], cx);
    assert!(!harness.is_on_screen("changes-ask-error", cx));
}

#[gpui::test]
fn a_failure_after_a_restart_takes_the_place_of_the_old_diff(cx: &mut TestAppContext) {
    let takod = takod_with(&[]);
    takod.set_reply(method::WORKTREE_WATCH, changed_file());
    takod.set_diff(Path::new(API), "a.ts", diff(2, 1));
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("file-/w/api/a.ts", cx));
    harness
        .takod
        .fail_with(method::WORKTREE_WATCH, git_failed(GIT_SAYS));
    harness.set_reachable(false);
    harness.takod.close();
    cx.run_until_parked();
    assert_on_screen(&harness, &[], cx);
    harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_on_screen(&harness, &[FAILED], cx);
    assert_eq!(shown_counts(&harness, cx), "");
}

#[gpui::test]
fn try_again_waits_for_takod(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    harness.set_reachable(false);
    harness.takod.close();
    cx.run_until_parked();
    let story = story(&harness, cx);
    story.update(cx, |story, cx| story.list_again(cx));
    cx.run_until_parked();
    assert_on_screen(&harness, &[FAILED], cx);
    assert_eq!(harness.calls_to(method::WORKTREE_WATCH), 1);
    harness
        .takod
        .set_reply(method::WORKTREE_WATCH, changed_file());
    harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert!(harness.is_on_screen("file-/w/api/a.ts", cx));
}

#[gpui::test]
fn each_session_has_its_own_failure(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    harness
        .takod
        .set_reply(method::WORKTREE_WATCH, json!({"worktrees": []}));
    let story = story(&harness, cx);
    let mut show = |session: &str| {
        story.update(cx, |story, cx| {
            story.show(Some(SessionId(session.to_string())), cx);
        });
        cx.run_until_parked();
        cx.read_entity(&story, |story, _| story.listing().cloned())
    };
    assert_eq!(show("web"), Some(Listing::Listed));
    assert_eq!(show("api"), Some(Listing::Listed));
}

#[gpui::test]
fn a_long_output_scrolls_in_its_own_box(cx: &mut TestAppContext) {
    let takod = takod_with(&[]);
    let output = [GIT_SAYS; 200].join("\n");
    takod.fail_with(method::WORKTREE_WATCH, git_failed(&output));
    let harness = open(takod, cx);
    let pane = bounds(&harness, "side-pane", cx);
    assert!(bounds(&harness, TRY_AGAIN, cx).bottom() <= pane.bottom());
    let output = bounds(&harness, OUTPUT_BOX, cx);
    let (text, button) = tops(&harness, cx);
    scroll_at(&harness, output.center(), -100., cx);
    assert_eq!(tops(&harness, cx), (text - px(100.), button));
    scroll_at(&harness, output.center(), 9_000., cx);
    assert_eq!(tops(&harness, cx), (text, button));
    harness.click(ASK, cx);
    assert_eq!(asked(&harness).len(), 1);
}

#[gpui::test]
fn at_the_end_of_the_output_the_wheel_scrolls_the_tab(cx: &mut TestAppContext) {
    let takod = takod_with(&[]);
    let output = [GIT_SAYS; 200].join("\n");
    takod.fail_with(method::WORKTREE_WATCH, git_failed(&output));
    let harness = open(takod, cx);
    let window = harness.window(cx).into();
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(1_400.), px(330.)));
    cx.run_until_parked();
    let place = bounds(&harness, OUTPUT_BOX, cx).origin + point(px(20.), px(20.));
    let (text, button) = tops(&harness, cx);
    scroll_at(&harness, place, -9_000., cx);
    let (text_at_the_end, unmoved) = tops(&harness, cx);
    assert!(text_at_the_end < text);
    assert_eq!(unmoved, button);
    scroll_at(&harness, place, -30., cx);
    let (_, moved) = tops(&harness, cx);
    assert!(moved < button);
}

#[gpui::test]
fn a_short_output_has_no_box(cx: &mut TestAppContext) {
    let harness = cant_list(cx);
    assert!(!harness.is_on_screen(OUTPUT_BOX, cx));
}

fn tops(harness: &Harness, cx: &mut TestAppContext) -> (Pixels, Pixels) {
    let text = bounds(harness, "changes-output-text", cx).top();
    (text, bounds(harness, TRY_AGAIN, cx).top())
}
