use super::*;

mod repo;
mod undo;

const COURSE: &str = "/w/course";
const SINCE: &str = "since-course";
const LEFT_OUT: &str = "left-out-course";
const AS_IT_WAS: &str = "no-changes-in-your-folder";

fn course(changes: &[Change]) -> Value {
    let mut folder = worktree(COURSE, "writer", changes);
    folder["repo"] = json!("folder/9f2c1e0");
    folder["branch"] = json!(null);
    folder["since"] = json!({
        "arm": "writer",
        "at": "2026-12-25T14:02:00Z",
        "started_again": false,
    });
    folder
}

fn with_left_out(mut folder: Value) -> Value {
    folder["left_out"] = json!([{"path": ".env", "why": "often_holds_secrets"}]);
    folder
}

fn open_with(shown: &[Value], cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(shown);
    takod.set_reply(
        method::SESSION_GET,
        api_session(vec![listed_arm("writer", "claude-code", false)]),
    );
    for folder in [API, COURSE] {
        takod.set_diff(Path::new(folder), "a.ts", diff(2, 1));
    }
    open(takod, cx)
}

#[gpui::test]
fn the_bar_and_the_note_are_above_the_first_file(cx: &mut TestAppContext) {
    let harness = open_with(&[with_left_out(course(&[change("a.ts", 2)]))], cx);
    let tab = bounds(&harness, "diff-tab", cx);
    let since = bounds(&harness, SINCE, cx);
    let left_out = bounds(&harness, LEFT_OUT, cx);
    let file = bounds(&harness, "file-/w/course/a.ts", cx);
    assert!(tab.bottom() <= since.top());
    assert_eq!(since.size.height, px(44.));
    assert_eq!(since.bottom(), left_out.top());
    assert_eq!(left_out.bottom(), file.top());
    let asked = harness.takod.sent(method::DIFF_GET);
    assert_eq!(
        asked,
        [json!({"session": "api", "worktree": COURSE, "path": "a.ts"})]
    );

    harness.click("files-tab", cx);
    assert!(!harness.is_on_screen(SINCE, cx));
}

#[gpui::test]
fn a_plain_folder_has_nothing_for_a_pull_request(cx: &mut TestAppContext) {
    let harness = open_with(&[course(&[change("a.ts", 2)])], cx);
    assert!(harness.takod.sent(method::PULL_REQUEST_GET).is_empty());
    assert!(!harness.is_on_screen("pull-requests-tab", cx));

    let with_a_repo = [
        course(&[change("a.ts", 2)]),
        worktree(API, "writer", &[change("a.ts", 2)]),
    ];
    let harness = open_with(&with_a_repo, cx);
    assert!(!harness.takod.sent(method::PULL_REQUEST_GET).is_empty());
}

#[gpui::test]
fn a_new_file_tako_doesnt_copy_shows_right_away(cx: &mut TestAppContext) {
    let harness = open_with(&[course(&[change("a.ts", 2)])], cx);
    assert!(!harness.is_on_screen(LEFT_OUT, cx));
    let mut changed = with_left_out(course(&[change("a.ts", 2)]));
    changed["revision"] = json!(2);
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(changed));
    cx.run_until_parked();
    assert!(harness.is_on_screen(LEFT_OUT, cx));
}

#[gpui::test]
fn a_folder_with_no_change_is_as_it_was(cx: &mut TestAppContext) {
    let harness = open_with(&[with_left_out(course(&[]))], cx);
    assert!(harness.is_on_screen(AS_IT_WAS, cx));
    assert!(harness.is_on_screen(LEFT_OUT, cx));
    for hidden in [SINCE, "no-changes"] {
        assert!(!harness.is_on_screen(hidden, cx), "{hidden}");
    }
}

#[gpui::test]
fn a_repo_and_a_plain_folder_both_show(cx: &mut TestAppContext) {
    let shown = [
        worktree(API, "writer", &[change("a.ts", 2)]),
        course(&[change("a.ts", 2)]),
    ];
    let harness = open_with(&shown, cx);
    for part in [SINCE, "file-/w/api/a.ts", "file-/w/course/a.ts"] {
        assert!(harness.is_on_screen(part, cx), "{part}");
    }
}

#[gpui::test]
fn your_other_folder_shows_only_when_something_changed_there(cx: &mut TestAppContext) {
    let mut other = with_left_out(course(&[]));
    other["arms"] = json!([]);
    let api = worktree(API, "writer", &[change("a.ts", 2)]);
    let harness = open_with(&[api, other.clone()], cx);
    assert!(!harness.is_on_screen(SINCE, cx));
    assert!(!harness.is_on_screen(LEFT_OUT, cx));

    let mut changed = with_left_out(course(&[change("a.ts", 2)]));
    changed["arms"] = json!([]);
    changed["revision"] = json!(2);
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(changed));
    cx.run_until_parked();
    assert!(harness.is_on_screen(SINCE, cx));
}

#[gpui::test]
fn a_gone_folder_says_so(cx: &mut TestAppContext) {
    let mut gone = course(&[]);
    gone["watching"] = json!("gone");
    let harness = open_with(&[gone], cx);
    assert_eq!(
        body(&harness, COURSE, cx),
        Some(Body::Gone { is_plain: true })
    );
    assert!(!harness.is_on_screen(SINCE, cx));
    harness.click("ask-an-agent", cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(sent[0]["shown"]["message"], "The folder is gone.");
    assert_eq!(sent[0]["source"]["session"], "api");
}
