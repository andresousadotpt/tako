use tako_protocol::pull_request::{CantOpenData, CantOpenReason, RepoProgress, SendStep};

use super::*;
use crate::pull_requests::card::{PushState, ReviewLine, RowHead};

const API_IS_MERGED: &str = "#212 is merged, so this opens a new PR";

fn checks(harness: &Harness) -> usize {
    let sent = harness.takod.sent(method::PULL_REQUEST_CHECK_MERGED);
    sent.len()
}

fn opens_a_new_pr() -> ReviewLine {
    ReviewLine::OpensANewPr(API_IS_MERGED.to_string())
}

#[gpui::test]
fn the_card_asks_the_host_and_says_that_a_new_pr_opens(cx: &mut TestAppContext) {
    let harness = open(changes_to_push(), cx);
    harness.takod.merge_on_the_host(worktree("api"));
    harness.click("push-changes", cx);
    assert_eq!(checks(&harness), 1);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 1 PR and open 1 new PR?");
    assert_eq!(
        (shown.push.as_str(), shown.push_state),
        ("Push and open 1 PR", PushState::Ready)
    );
    let note = "The box is the commit message, and the title of the new PR.";
    assert_eq!(shown.notes, [note]);
    let [api, sync] = shown.rows.as_slice() else {
        panic!("{:?} show", shown.rows);
    };
    assert_eq!(
        (api.head, sync.head),
        (RowHead::CommitMessage, RowHead::Name)
    );
    let expected = [
        ReviewLine::Branch("tako/retry → acme/api main".to_string()),
        ReviewLine::Files("1 file to commit: routes/sync.ts".to_string()),
        opens_a_new_pr(),
    ];
    assert_eq!(api.lines, expected);
    let goes_into = ReviewLine::GoesInto("Goes into #88".to_string());
    assert_eq!(sync.lines.last(), Some(&goes_into));
    harness.click("push-and-open", cx);
    assert_eq!(opens(&harness)[0]["revision"], 2);
}

#[gpui::test]
fn only_merged_prs_make_it_a_card_about_new_prs(cx: &mut TestAppContext) {
    let harness = review_changes(every_one_is_merged(), cx);
    assert_eq!(checks(&harness), 0);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 1 PR?");
    assert_eq!(shown.push, "Push and open 1 PR");
    assert!(shown.notes.is_empty() && shown.hooks_are_off);
    assert_eq!(shown.rows.len(), 1);
    assert_eq!(shown.rows[0].lines.last(), Some(&opens_a_new_pr()));
    assert_in_the_sidebar(Tone::Working, "Changes to push", cx);
    harness.click("push-and-open", cx);
    let running = told(&harness, cx);
    assert_eq!(running.title, "Opening 1 PR…");
    assert_eq!(running.notes, ["No PR opens until the branch is pushed."]);
    assert_in_the_sidebar(Tone::Quiet, "Opening 1 PR…", cx);
}

#[gpui::test]
fn a_merged_repo_you_uncheck_leaves_a_push_of_changes(cx: &mut TestAppContext) {
    let harness = review_changes(one_merged_and_one_open(), cx);
    harness.click("include-api", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 1 PR?");
    assert_eq!(shown.push, "Push changes");
}

#[gpui::test]
fn new_commits_after_a_merge_show_the_title_of_the_new_pr(cx: &mut TestAppContext) {
    let mut state = one_merged_and_one_open();
    let api = &mut state.draft.repos[API];
    api.files_to_commit.clear();
    api.new_commits = 1;
    let harness = review_changes(state, cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.rows[0].head, RowHead::Title);
    assert_eq!(shown.push_state, PushState::Ready);
    assert!(shown.notes.is_empty());
    assert!(harness.is_on_screen("pr-title-api", cx));
}

#[gpui::test]
fn a_host_that_doesnt_answer_still_shows_the_card(cx: &mut TestAppContext) {
    let harness = open(changes_to_push(), cx);
    harness.takod.merge_on_the_host(worktree("api"));
    let error = RpcError::internal("No answer.");
    harness
        .takod
        .fail_with(method::PULL_REQUEST_CHECK_MERGED, error);
    harness.click("push-changes", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 2 PRs?");
    assert_eq!(shown.push_state, PushState::Ready);
}

#[gpui::test]
fn a_merge_after_you_looked_asks_you_again(cx: &mut TestAppContext) {
    let harness = review_changes(changes_to_push(), cx);
    let mut merged = one_merged_and_one_open();
    merged.draft.revision += 1;
    let stale = RpcError::cant_open(CantOpenData::because(CantOpenReason::Revision));
    harness.takod.fail_with(method::PULL_REQUEST_OPEN, stale);
    harness.takod.set_pull_requests(merged);
    harness.click("push-and-open", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 1 PR and open 1 new PR?");
    let look = "api changed after you looked at it. Look again before you push.";
    assert_eq!(shown.reason.as_deref(), Some(look));
    assert_eq!(shown.push_state, PushState::AfterAnotherLook);
    assert_eq!(opens(&harness).len(), 1);
}

#[gpui::test]
fn a_merge_you_didnt_see_isnt_pushed(cx: &mut TestAppContext) {
    let harness = review_changes(changes_to_push(), cx);
    let mut merged = one_merged_and_one_open();
    merged.draft.revision = 0;
    harness.takod.set_pull_requests(merged);
    harness.click("commit-message-api", cx);
    type_text(&harness, "!", cx);
    harness.click("push-and-open", cx);
    assert!(opens(&harness).is_empty());
    reviewed(&harness, cx);
}

fn api_stops_at(done: SendStep, is_merged: bool) -> PullRequests {
    let mut state = changes_that_dont_push();
    state.draft.revision = 10;
    let failed = state.draft.repos[SYNC_SERVICE].failed.take();
    let api = &mut state.draft.repos[API];
    api.is_merged = is_merged;
    api.is_as_tako_left_it = true;
    api.new_commits = 1;
    api.failed = failed;
    state.progress = vec![RepoProgress {
        worktree: api.worktree.clone(),
        had_a_pull_request: true,
        was_merged: is_merged,
        added_later: false,
        doing: None,
        done: Some(done),
    }];
    state
}

#[gpui::test]
fn try_again_doesnt_open_a_new_pr_for_a_merge_you_didnt_see(cx: &mut TestAppContext) {
    let harness = review_changes(changes_to_push(), cx);
    harness.click("push-and-open", cx);
    hear(&harness, &api_stops_at(SendStep::Commit, true), cx);
    harness.click("push-try-again", cx);
    assert_eq!(opens(&harness).len(), 1);
    reviewed(&harness, cx);
}

#[gpui::test]
fn try_again_in_a_new_app_asks_before_a_new_pr_after_a_merge(cx: &mut TestAppContext) {
    let mut state = api_stops_at(SendStep::Push, true);
    for repo in &mut state.draft.repos {
        repo.is_pushed = true;
    }
    let harness = open(state, cx);
    harness.click("push-try-again", cx);
    assert!(opens(&harness).is_empty());
    reviewed(&harness, cx);
}

#[gpui::test]
fn a_new_pr_that_doesnt_open_isnt_the_merged_one(cx: &mut TestAppContext) {
    let mut state = api_stops_at(SendStep::Push, true);
    let mut sync = state.progress[0].clone();
    sync.worktree = worktree("sync-service");
    state.progress.push(sync);
    let api = state.draft.repos[API].failed.take();
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.failed = api.map(|mut failed| {
        failed.step = SendStep::Open;
        failed
    });
    sync.is_merged = true;
    let harness = open(state, cx);
    let shown = told(&harness, cx);
    let expected = (RepoMark::Waits, said("Waits for sync-service"));
    assert_eq!(rows_of(&shown)[0], expected);
    assert_in_the_sidebar(Tone::Failed, "1 of 3 PRs open", cx);
}

#[gpui::test]
fn a_merged_repo_with_nothing_new_isnt_on_the_card(cx: &mut TestAppContext) {
    let mut state = every_one_is_merged();
    let api = &mut state.draft.repos[API];
    api.files_to_commit.clear();
    api.is_pushed = true;
    state.pull_requests.truncate(2);
    let harness = review(state, cx);
    let shown = reviewed(&harness, cx);
    let repos: Vec<&str> = shown.rows.iter().map(|row| row.repo.0.as_str()).collect();
    let expected = ["github.com/acme/sync-service", "github.com/acme/web"];
    assert_eq!(repos, expected);
}
