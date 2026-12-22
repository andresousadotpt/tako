use tako_protocol::storage::RepoId;
use tako_protocol::worktree::GitFailedData;

use super::unlisted::{FAILED, LOADING, assert_on_screen, changed_file};
use super::*;

const BAND: &str = "older-changes";
const WAITING: &str = "older-changes-loading";
const TRY_AGAIN: &str = "changes-try-again";
const ASK: &str = "changes-ask-an-agent";
const FILE: &str = "file-/w/api/a.ts";
const GIT_SAYS: &str = "fatal: unable to read tree 8f3c1a2e";

fn failing(mut worktree: Value) -> Value {
    worktree["failed"] = json!({
        "at": "2026-12-21T12:08:00Z",
        "error": GitFailedData {
            command: Some("git status".to_string()),
            repo: Some(RepoId(worktree["repo"].as_str().unwrap().to_string())),
            exit: Some(128),
            output: GIT_SAYS.to_string(),
        },
    });
    worktree
}

fn api() -> Value {
    worktree(API, "reader", &[change("a.ts", 2)])
}

fn tell(harness: &Harness, changed: Value, cx: &mut TestAppContext) {
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(changed));
    cx.run_until_parked();
}

fn with_changes(cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(&[]);
    takod.set_reply(method::WORKTREE_WATCH, changed_file());
    takod.set_diff(Path::new(API), "a.ts", diff(2, 1));
    open(takod, cx)
}

fn with_older_changes(cx: &mut TestAppContext) -> Harness {
    let harness = with_changes(cx);
    tell(&harness, failing(api()), cx);
    harness
}

#[gpui::test]
fn a_later_failure_shows_over_the_older_changes_in_both_tabs(cx: &mut TestAppContext) {
    let harness = with_changes(cx);
    assert!(!harness.is_on_screen(BAND, cx));
    tell(&harness, failing(api()), cx);
    assert!(harness.is_on_screen(BAND, cx));
    let band = bounds(&harness, BAND, cx);
    assert!(bounds(&harness, FILE, cx).top() >= band.bottom());
    assert_eq!(shown_counts(&harness, cx), "+2 −1");
    harness.click("files-tab", cx);
    assert!(harness.is_on_screen(BAND, cx));
    assert!(harness.is_on_screen("file-row-/w/api/a.ts", cx));
    harness.click("terminal-tab-button", cx);
    assert!(!harness.is_on_screen(BAND, cx));
}

#[gpui::test]
fn the_next_good_read_takes_the_band_away(cx: &mut TestAppContext) {
    let harness = with_older_changes(cx);
    tell(&harness, api(), cx);
    assert!(!harness.is_on_screen(BAND, cx));
    assert!(harness.is_on_screen(FILE, cx));
}

#[gpui::test]
fn try_again_changes_only_its_button(cx: &mut TestAppContext) {
    let harness = with_older_changes(cx);
    let before = bounds(&harness, BAND, cx);
    harness.takod.close_on(method::WORKTREE_WATCH);
    harness.click(TRY_AGAIN, cx);
    assert!(harness.is_on_screen(WAITING, cx));
    assert!(!harness.is_on_screen(TRY_AGAIN, cx));
    assert!(harness.is_on_screen(ASK, cx));
    assert!(harness.is_on_screen(FILE, cx));
    assert_eq!(bounds(&harness, BAND, cx), before);
    harness.click(WAITING, cx);
    let story = story(&harness, cx);
    story.update(cx, |story, cx| story.list_again(cx));
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::WORKTREE_WATCH), 2);
}

#[gpui::test]
fn try_again_that_fails_too_brings_the_button_back(cx: &mut TestAppContext) {
    let harness = with_older_changes(cx);
    harness.takod.set_reply(
        method::WORKTREE_WATCH,
        json!({"worktrees": [failing(api())]}),
    );
    harness.click(TRY_AGAIN, cx);
    assert_eq!(harness.calls_to(method::WORKTREE_WATCH), 2);
    assert!(harness.is_on_screen(BAND, cx));
    assert!(harness.is_on_screen(TRY_AGAIN, cx));
    harness
        .takod
        .set_reply(method::WORKTREE_WATCH, changed_file());
    harness.click(TRY_AGAIN, cx);
    assert!(!harness.is_on_screen(BAND, cx));
}

#[gpui::test]
fn try_again_with_no_answer_keeps_the_older_changes(cx: &mut TestAppContext) {
    let harness = with_older_changes(cx);
    tell(&harness, api(), cx);
    harness.takod.time_out_on(method::WORKTREE_WATCH);
    let story = story(&harness, cx);
    for session in [None, Some("api".to_string())] {
        story.update(cx, |story, cx| {
            story.show(session.map(tako_protocol::types::SessionId), cx);
        });
        cx.run_until_parked();
    }
    assert!(harness.is_on_screen(BAND, cx));
    assert!(harness.is_on_screen(FILE, cx));
    assert_on_screen(&harness, &[], cx);
    harness.click(ASK, cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(sent[0]["shown"]["message"], "takod didn't answer in time.");
}

#[gpui::test]
fn other_repos_keep_updating_under_the_band(cx: &mut TestAppContext) {
    let harness = with_changes(cx);
    tell(&harness, failing(api()), cx);
    let web = worktree(WEB, "writer", &[change("b.ts", 5)]);
    tell(&harness, web, cx);
    assert!(harness.is_on_screen(BAND, cx));
    assert_eq!(shown_counts(&harness, cx), "+7 −2");
}

#[gpui::test]
fn with_two_failing_repos_the_band_names_one_and_then_the_other(cx: &mut TestAppContext) {
    let harness = with_changes(cx);
    let web = worktree(WEB, "writer", &[change("b.ts", 5)]);
    tell(&harness, failing(web.clone()), cx);
    tell(&harness, failing(api()), cx);
    let story = story(&harness, cx);
    let named_repo = |cx: &mut TestAppContext| {
        cx.read_entity(&story, |story, _| {
            let repo = story.older_changes()?.cant.why.repo()?;
            Some(repo.0.clone())
        })
    };
    assert_eq!(named_repo(cx).as_deref(), Some("github.com/acme/api"));
    tell(&harness, api(), cx);
    assert_eq!(named_repo(cx).as_deref(), Some("github.com/acme/web"));
    assert!(harness.is_on_screen(BAND, cx));
    assert_eq!(shown_counts(&harness, cx), "+7 −2");
    tell(&harness, web, cx);
    assert!(!harness.is_on_screen(BAND, cx));
}

#[gpui::test]
fn ask_an_agent_names_the_repo_that_failed(cx: &mut TestAppContext) {
    let harness = with_older_changes(cx);
    harness.takod.fail_with(
        method::ERROR_ASK,
        RpcError::new(tako_protocol::code::INTERNAL_ERROR, "The disk is full."),
    );
    harness.click(ASK, cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(
        sent[0]["source"],
        json!({"kind": "changes", "session": "api", "repo": "github.com/acme/api"})
    );
    assert_eq!(sent[0]["shown"]["output"], GIT_SAYS);
    let story = story(&harness, cx);
    let ask_error = |cx: &mut TestAppContext| {
        cx.read_entity(&story, |story, _| {
            story.changes_ask_error().map(str::to_string)
        })
    };
    assert!(ask_error(cx).unwrap().contains("The disk is full."));
    tell(&harness, api(), cx);
    assert_eq!(ask_error(cx), None);
}

#[gpui::test]
fn a_worktree_with_no_changes_can_fail_too(cx: &mut TestAppContext) {
    let harness = open(takod_with(&[worktree(API, "reader", &[])]), cx);
    tell(&harness, failing(worktree(API, "reader", &[])), cx);
    assert!(harness.is_on_screen(BAND, cx));
    assert_on_screen(&harness, &["no-changes"], cx);
}

#[gpui::test]
fn the_band_stays_while_takod_comes_back(cx: &mut TestAppContext) {
    let harness = with_older_changes(cx);
    harness.set_reachable(false);
    harness.takod.close();
    cx.run_until_parked();
    assert!(harness.is_on_screen(BAND, cx));
    harness.takod.close_on(method::WORKTREE_WATCH);
    harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert!(harness.is_on_screen(WAITING, cx));
    assert!(harness.is_on_screen(FILE, cx));
    for part in [FAILED, LOADING] {
        assert!(!harness.is_on_screen(part, cx), "{part}");
    }
}
