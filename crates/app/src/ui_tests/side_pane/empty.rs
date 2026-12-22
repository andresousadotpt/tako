use super::narrow::{open_at, resize};
use super::*;
use crate::ui_tests::WEB_FOLDER;

const NEW_TERMINAL: &str = "new-terminal-from-diff";

fn takod_with_no_arms() -> Arc<FakeTakod> {
    let takod = takod_with(&[]);
    takod.set_reply(method::SESSION_GET, api_session(Vec::new()));
    takod
}

fn no_changes() -> Arc<FakeTakod> {
    takod_with(&[worktree(API, "writer", &[])])
}

fn change_a_file(harness: &Harness, cx: &mut TestAppContext) {
    harness.takod.set_diff(Path::new(API), "a.ts", diff(2, 2));
    let newer = Change {
        revision: 2,
        ..change("a.ts", 2)
    };
    let changed = worktree(API, "writer", &[newer]);
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(changed));
    cx.run_until_parked();
}

fn opened_terminals(harness: &Harness) -> Vec<Value> {
    let sent = harness.takod.sent(method::TERMINAL_OPEN);
    sent.iter().map(|sent| sent["start"].clone()).collect()
}

#[gpui::test]
fn a_session_with_no_arms_has_the_pane(cx: &mut TestAppContext) {
    let harness = open(takod_with_no_arms(), cx);
    for part in ["new-arm-state", "side-pane", "no-changes", NEW_TERMINAL] {
        assert!(harness.is_on_screen(part, cx), "{part} isn't on screen");
    }
    let composer = bounds(&harness, "composer", cx);
    assert!(composer.right() < bounds(&harness, "side-pane", cx).left());
}

#[gpui::test]
fn a_session_with_no_changes_has_the_pane_with_empty_tabs(cx: &mut TestAppContext) {
    let harness = open(no_changes(), cx);
    assert!(harness.is_on_screen("no-changes", cx));
    assert!(harness.is_on_screen(NEW_TERMINAL, cx));
    assert!(!harness.is_on_screen("thread-tab", cx));

    harness.click("files-tab", cx);
    assert!(harness.is_on_screen("no-changed-files", cx));
    assert!(!harness.is_on_screen(NEW_TERMINAL, cx));

    harness.click("terminal-tab-button", cx);
    assert!(harness.is_on_screen("no-terminal", cx));
}

#[gpui::test]
fn plus_arm_keeps_the_pane(cx: &mut TestAppContext) {
    let harness = open(no_changes(), cx);
    harness.click("new-arm-chip", cx);
    assert!(harness.is_on_screen("new-arm-state", cx));
    assert!(harness.is_on_screen("no-changes", cx));
}

#[gpui::test]
fn a_narrow_session_with_no_changes_has_the_thread_first(cx: &mut TestAppContext) {
    let harness = open_at(900., no_changes(), cx);
    assert!(harness.is_on_screen("thread-tab", cx));
    assert!(harness.is_on_screen("composer-input", cx));
    assert!(!harness.is_on_screen("no-changes", cx));

    harness.click("diff-tab", cx);
    assert!(harness.is_on_screen("no-changes", cx));
    assert!(!harness.is_on_screen("composer-input", cx));
}

#[gpui::test]
fn a_narrow_session_with_no_arms_has_the_thread_first(cx: &mut TestAppContext) {
    let harness = open_at(900., takod_with_no_arms(), cx);
    assert!(harness.is_on_screen("thread-tab", cx));
    assert!(harness.is_on_screen("new-arm-state", cx));
    harness.click("diff-tab", cx);
    assert!(!harness.is_on_screen("new-arm-state", cx));
    resize(&harness, 1_400., cx);
    assert!(harness.is_on_screen("new-arm-state", cx));
    assert!(harness.is_on_screen("no-changes", cx));
}

#[gpui::test]
fn the_button_opens_a_terminal_in_the_first_folder(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let takod = no_changes();
    let mut two_folders = api_session(vec![listed_arm("writer", "claude-code", true)]);
    two_folders["folders"] = json!([API_FOLDER, WEB_FOLDER]);
    takod.set_reply(method::SESSION_GET, two_folders);
    let harness = open(takod, cx);
    harness.click(NEW_TERMINAL, cx);
    assert_eq!(
        opened_terminals(&harness),
        [json!({"kind": "shell", "folder": API_FOLDER})]
    );
    assert!(harness.is_on_screen("terminal-tab", cx));
    assert!(!harness.is_on_screen("no-changes", cx));
}

#[gpui::test]
fn the_empty_diff_tab_turns_into_the_diff(cx: &mut TestAppContext) {
    let harness = open(no_changes(), cx);
    change_a_file(&harness, cx);
    assert!(!harness.is_on_screen("no-changes", cx));
    assert!(harness.is_on_screen("file-/w/api/a.ts", cx));
}

#[gpui::test]
fn a_changed_file_leaves_you_on_your_tab(cx: &mut TestAppContext) {
    let harness = open(no_changes(), cx);
    harness.click("terminal-tab-button", cx);
    change_a_file(&harness, cx);
    assert!(harness.is_on_screen("terminal-tab", cx));
    assert!(!harness.is_on_screen("file-/w/api/a.ts", cx));

    harness.click("files-tab", cx);
    assert!(harness.is_on_screen("file-row-/w/api/a.ts", cx));
    assert!(!harness.is_on_screen("no-changed-files", cx));
}

#[gpui::test]
fn a_changed_file_leaves_you_on_the_thread_in_a_narrow_window(cx: &mut TestAppContext) {
    let harness = open_at(900., no_changes(), cx);
    change_a_file(&harness, cx);
    assert!(harness.is_on_screen("composer-input", cx));
    assert!(!harness.is_on_screen("file-/w/api/a.ts", cx));
}
