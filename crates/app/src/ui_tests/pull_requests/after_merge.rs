use super::*;
use crate::pull_requests::after_merge::{AfterMerge, LeftWorktree};

fn shown(harness: &Harness, cx: &mut TestAppContext) -> AfterMerge {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            view.after_merge().read(cx).shown(cx)
        })
        .unwrap()
}

fn worktree_of_sync() -> PathBuf {
    merged_with_changes().left_worktrees[0].worktree.clone()
}

#[gpui::test]
fn the_thread_says_that_every_pr_is_merged(cx: &mut TestAppContext) {
    let harness = open(all_open(), cx);
    assert!(shown(&harness, cx).is_empty());
    hear(&harness, &all_merged(), cx);
    let line = shown(&harness, cx).merged;
    assert_eq!(line.as_deref(), Some("All 3 PRs are merged."));
    let mut one_is_open = all_merged();
    one_is_open.ended.pop();
    hear(&harness, &one_is_open, cx);
    assert!(shown(&harness, cx).is_empty());
}

#[gpui::test]
fn you_keep_a_worktree_with_changes(cx: &mut TestAppContext) {
    let harness = open(merged_with_changes(), cx);
    harness.click("keep-worktree", cx);
    let sent = harness.takod.sent(method::PULL_REQUEST_KEEP_WORKTREE);
    let expected = json!({"session": session(), "worktree": worktree_of_sync()});
    assert_eq!(sent, [expected]);
    assert_eq!(shown(&harness, cx).left, []);
}

#[gpui::test]
fn a_delete_sends_the_revision_you_saw(cx: &mut TestAppContext) {
    let harness = open(merged_with_changes(), cx);
    harness.click("delete-worktree", cx);
    let sent = harness.takod.sent(method::PULL_REQUEST_DELETE_WORKTREE);
    let discard = json!({"worktree": worktree_of_sync(), "revision": 7});
    assert_eq!(sent, [json!({"session": session(), "discard": discard})]);
    assert_eq!(shown(&harness, cx).left, []);
}

#[gpui::test]
fn a_delete_that_fails_says_why_and_keeps_the_question(cx: &mut TestAppContext) {
    let harness = open(merged_with_changes(), cx);
    let error = RpcError::invalid_request("The worktree changed. Look again before you delete it.");
    harness
        .takod
        .fail_with(method::PULL_REQUEST_DELETE_WORKTREE, error);
    harness.click("delete-worktree", cx);
    let why = trouble(&harness, cx).unwrap();
    assert!(why.contains("The worktree changed."), "{why}");
    assert_eq!(shown(&harness, cx).left.len(), 1);
}

#[gpui::test]
fn a_worktree_with_an_env_file_has_no_buttons(cx: &mut TestAppContext) {
    let harness = open(merged_with_an_env_file(), cx);
    let left = shown(&harness, cx).left;
    assert!(matches!(left.as_slice(), [LeftWorktree::Kept(_)]));
}
