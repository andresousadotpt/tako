use tako_protocol::arm::{ArmId, NewWorktreeUpdate};
use tako_protocol::git_host::HostType;

use super::*;
use crate::labels::push;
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

fn line_in_the_thread(
    is_newest: bool,
    had_a_pull_request: bool,
    cx: &mut TestAppContext,
) -> String {
    let harness = open(all_merged(), cx);
    let updates = go_on_after_a_merge(is_newest, had_a_pull_request);
    for update in updates.clone() {
        let update = json!({"arm": "writer", "update": update});
        harness.takod.notify_app(method::ARM_UPDATE, Some(update));
    }
    cx.run_until_parked();
    assert!(harness.is_on_screen("new-worktree", cx));
    let new = NewWorktreeUpdate::of(&updates[1]).unwrap();
    push::goes_on_in(&new, "sync-service", &ArmId("writer-1".to_string()))
}

#[gpui::test]
fn the_thread_says_that_the_arm_works_in_a_new_worktree(cx: &mut TestAppContext) {
    assert_eq!(
        line_in_the_thread(true, true, cx),
        "sync-service's PR is merged, so writer-1 works in a new worktree, from the newest main."
    );
}

#[gpui::test]
fn the_thread_says_when_the_base_isnt_the_newest(cx: &mut TestAppContext) {
    assert_eq!(
        line_in_the_thread(false, true, cx),
        "tako couldn't get the newest main of sync-service. writer-1 starts from the one on your Mac."
    );
}

#[gpui::test]
fn the_new_worktree_names_the_base_when_there_was_no_pr(cx: &mut TestAppContext) {
    assert_eq!(
        line_in_the_thread(true, false, cx),
        "sync-service's changes are in main, so writer-1 works in a new worktree, from the newest main."
    );
}

fn merged_line(state: PullRequests, cx: &mut TestAppContext) -> Option<String> {
    let harness = open(state, cx);
    shown(&harness, cx).merged
}

#[gpui::test]
fn one_repo_with_no_pr_names_its_base_branch(cx: &mut TestAppContext) {
    let mut state = one_merged_with_no_pr();
    state.merged_with_no_pr[0].base = "release/2\u{202e}".to_string();
    let line = merged_line(state, cx).unwrap();
    assert_eq!(line, "Your changes are in release/2<U+202E>.");
}

#[gpui::test]
fn several_repos_count_the_ones_with_a_pr_too(cx: &mut TestAppContext) {
    let harness = open(some_merged_with_no_pr(), cx);
    let line = |cx: &mut TestAppContext| shown(&harness, cx).merged;
    let all = "Your changes in all 3 repos are merged.";
    assert_eq!(line(cx).as_deref(), Some(all));
    let mut two = some_merged_with_no_pr();
    two.pull_requests.truncate(1);
    hear(&harness, &two, cx);
    let both = "Your changes in both repos are merged.";
    assert_eq!(line(cx).as_deref(), Some(both));
    let mut one_is_open = some_merged_with_no_pr();
    one_is_open.ended.pop();
    hear(&harness, &one_is_open, cx);
    assert_eq!(line(cx), None);
}

#[gpui::test]
fn work_in_another_repo_that_isnt_merged_hides_the_line(cx: &mut TestAppContext) {
    let mut state = one_merged_with_no_pr();
    let mut web = all_open().draft.repos.swap_remove(WEB_APP);
    web.host_type = Some(HostType::Other);
    web.included = false;
    state.draft.repos = vec![web];
    assert_eq!(merged_line(state, cx), None);
}

fn first_sentences(state: PullRequests, cx: &mut TestAppContext) -> String {
    let harness = open(state, cx);
    let shown = shown(&harness, cx);
    assert_eq!(shown.merged.as_deref(), Some("Your changes are in main."));
    match shown.left.as_slice() {
        [LeftWorktree::Asks(asked)] => asked.parts[0].why.clone(),
        left => panic!("{left:?}"),
    }
}

#[gpui::test]
fn the_question_about_changes_names_the_base_branch(cx: &mut TestAppContext) {
    assert_eq!(
        first_sentences(no_pr_and_changes(), cx),
        "Its changes are in main, but 2 files here aren't committed. You lose their changes. Files git ignores, like .env, are deleted too."
    );
}

#[gpui::test]
fn the_question_about_submodules_names_the_base_branch(cx: &mut TestAppContext) {
    assert_eq!(
        first_sentences(no_pr_and_submodule_commits(), cx),
        "Its changes are in main, but 2 commits in submodules aren't pushed. You lose them. To keep them, push them from each submodule first. Files git ignores, like .env, are deleted too."
    );
}

#[gpui::test]
fn the_kept_card_is_the_same_with_no_pr(cx: &mut TestAppContext) {
    let harness = open(merged_with_an_env_file(), cx);
    let with_a_pr = shown(&harness, cx).left;
    hear(&harness, &no_pr_and_an_env_file(), cx);
    assert_eq!(shown(&harness, cx).left, with_a_pr);
}
