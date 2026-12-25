use tako_protocol::pull_request::{
    CantOpenData, CantOpenReason, PullRequestEnd, RepoProgress, SendStep,
};

use super::*;
use crate::pull_requests::card::{PushState, ReviewLine, RowHead, ToldTone};

const API_IS_MERGED: &str = "#212 is merged, so this opens a new PR";
const API_IS_CLOSED: &str = "#212 is closed, so this opens a new PR";

fn checks(harness: &Harness) -> usize {
    let sent = harness.takod.sent(method::PULL_REQUEST_CHECK_ENDED);
    sent.len()
}

fn opens_a_new_pr(why: &str) -> ReviewLine {
    ReviewLine::OpensANewPr(why.to_string())
}

#[gpui::test]
fn the_card_asks_the_host_and_says_that_a_new_pr_opens(cx: &mut TestAppContext) {
    let harness = open(changes_to_push(), cx);
    harness
        .takod
        .end_on_the_host(worktree("api"), PullRequestEnd::Merged);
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
        opens_a_new_pr(API_IS_MERGED),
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
    assert_eq!(
        shown.rows[0].lines.last(),
        Some(&opens_a_new_pr(API_IS_MERGED))
    );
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
fn new_commits_after_the_end_show_the_title_of_the_new_pr(cx: &mut TestAppContext) {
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
    harness
        .takod
        .end_on_the_host(worktree("api"), PullRequestEnd::Merged);
    let error = RpcError::internal("No answer.");
    harness
        .takod
        .fail_with(method::PULL_REQUEST_CHECK_ENDED, error);
    harness.click("push-changes", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 2 PRs?");
    assert_eq!(shown.push_state, PushState::Ready);
}

#[gpui::test]
fn a_closed_pr_gets_a_new_one(cx: &mut TestAppContext) {
    let harness = open(changes_to_push(), cx);
    harness
        .takod
        .end_on_the_host(worktree("api"), PullRequestEnd::Closed);
    harness.click("push-changes", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 1 PR and open 1 new PR?");
    assert_eq!(shown.push, "Push and open 1 PR");
    assert_eq!((shown.push_state, shown.reason), (PushState::Ready, None));
    let last = shown.rows[0].lines.last();
    assert_eq!(last, Some(&opens_a_new_pr(API_IS_CLOSED)));
    harness.click("push-and-open", cx);
    assert_eq!(opens(&harness)[0]["revision"], 2);
}

#[gpui::test]
fn a_closed_pr_can_be_open_again_so_the_card_asks_the_host(cx: &mut TestAppContext) {
    let mut state = one_closed_and_one_open();
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.new_commits = 0;
    let harness = review_changes(state, cx);
    assert_eq!(checks(&harness), 1);
}

fn ends_when_you_push(ended: PullRequests, cx: &mut TestAppContext) -> Harness {
    let harness = review_changes(changes_to_push(), cx);
    let stale = RpcError::cant_open(CantOpenData::because(CantOpenReason::Revision));
    harness.takod.fail_with(method::PULL_REQUEST_OPEN, stale);
    harness.takod.set_pull_requests(newer(ended));
    harness.click("push-and-open", cx);
    assert_eq!(opens(&harness).len(), 1);
    harness.takod.answer_again(method::PULL_REQUEST_OPEN);
    harness
}

fn asks_you_to_look_again(harness: &Harness, why: &str, line: &str, cx: &mut TestAppContext) {
    let shown = reviewed(harness, cx);
    assert_eq!(shown.title, "Push changes to 1 PR and open 1 new PR?");
    assert_eq!(shown.rows[0].lines.last(), Some(&opens_a_new_pr(line)));
    assert_eq!(shown.reason.as_deref(), Some(why));
    assert_eq!(
        (shown.push.as_str(), shown.push_state),
        ("Push and open 1 PR", PushState::Ready)
    );
    assert!(!harness.is_on_screen("show-the-changes", cx));
    assert!(harness.is_on_screen("cancel-the-push", cx));
    harness.click("push-and-open", cx);
    assert_eq!(opens(harness).len(), 2);
    assert_eq!(told(harness, cx).title, "Opening 1 PR…");
}

#[gpui::test]
fn a_merge_after_you_looked_asks_you_again(cx: &mut TestAppContext) {
    let harness = ends_when_you_push(one_merged_and_one_open(), cx);
    let why = "#212 was merged after you looked. Look again before you push.";
    asks_you_to_look_again(&harness, why, API_IS_MERGED, cx);
}

#[gpui::test]
fn a_close_after_you_looked_asks_you_again(cx: &mut TestAppContext) {
    let harness = ends_when_you_push(one_closed_and_one_open(), cx);
    let why = "#212 was closed after you looked. Look again before you push.";
    asks_you_to_look_again(&harness, why, API_IS_CLOSED, cx);
}

#[gpui::test]
fn changed_files_come_before_an_ended_pr(cx: &mut TestAppContext) {
    let harness = review_changes(changes_to_push(), cx);
    let mut state = newer(one_merged_and_one_open());
    state.draft.repos[SYNC_SERVICE].worktree_revision += 1;
    hear(&harness, &state, cx);
    let shown = reviewed(&harness, cx);
    let look = "sync-service changed after you looked at it. Look again before you push.";
    assert_eq!(shown.reason.as_deref(), Some(look));
    assert_eq!(shown.push_state, PushState::AfterAnotherLook);
    harness.click("show-the-changes", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!((shown.push_state, shown.reason), (PushState::Ready, None));
}

#[gpui::test]
fn a_pr_that_is_open_again_asks_you_to_look(cx: &mut TestAppContext) {
    let harness = review_changes(one_closed_and_one_open(), cx);
    hear(&harness, &newer(changes_to_push()), cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 2 PRs?");
    let look = "#212 was reopened after you looked. Look again before you push.";
    assert_eq!(shown.reason.as_deref(), Some(look));
    let api = &shown.rows[API];
    let goes_into = ReviewLine::GoesInto("Goes into #212".to_string());
    assert_eq!(api.lines.last(), Some(&goes_into));
    assert_eq!(
        (shown.push.as_str(), shown.push_state),
        ("Push changes", PushState::Ready)
    );
    assert!(!harness.is_on_screen("show-the-changes", cx));
    harness.click("push-and-open", cx);
    assert_eq!(opens(&harness).len(), 1);
}

#[gpui::test]
fn changed_files_come_before_a_reopened_pr(cx: &mut TestAppContext) {
    let harness = review_changes(one_closed_and_one_open(), cx);
    let mut state = newer(changes_to_push());
    state.draft.repos[API].worktree_revision += 1;
    hear(&harness, &state, cx);
    let shown = reviewed(&harness, cx);
    let look = "api changed after you looked at it. Look again before you push.";
    assert_eq!(shown.reason.as_deref(), Some(look));
    assert_eq!(shown.push_state, PushState::AfterAnotherLook);
}

fn an_end_you_didnt_see_isnt_pushed(mut ended: PullRequests, cx: &mut TestAppContext) {
    let harness = review_changes(changes_to_push(), cx);
    ended.draft.revision = 0;
    harness.takod.set_pull_requests(ended);
    harness.click("commit-message-api", cx);
    type_text(&harness, "!", cx);
    harness.click("push-and-open", cx);
    assert!(opens(&harness).is_empty());
    reviewed(&harness, cx);
}

#[gpui::test]
fn a_close_you_didnt_see_isnt_pushed(cx: &mut TestAppContext) {
    an_end_you_didnt_see_isnt_pushed(one_closed_and_one_open(), cx);
}

fn says_what_happened_during_the_push(
    harness: &Harness,
    how: PullRequestEnd,
    ended: &str,
    cx: &mut TestAppContext,
) {
    let shown = told(harness, cx);
    assert_eq!(shown.tone, ToldTone::Failed);
    assert_eq!(
        shown.title,
        format!("api's PR was {ended} while tako pushed")
    );
    let expected = [
        (RepoMark::Failed, RepoState::Ended { number: 212, how }),
        (RepoMark::Done, said("Pushed")),
    ];
    assert_eq!(rows_of(&shown), expected);
    let note = "Your commit is on tako/retry, but in no PR. Review again to open a new one.";
    assert_eq!(shown.notes, [note]);
    assert_eq!(labels(&shown), ["Review again", "Cancel"]);
    assert_in_the_sidebar(Tone::Failed, &format!("PR {ended}"), cx);
}

#[gpui::test]
fn a_merge_during_the_push_lets_you_review_a_new_pr(cx: &mut TestAppContext) {
    let harness = open(merged_during_the_push(), cx);
    says_what_happened_during_the_push(&harness, PullRequestEnd::Merged, "merged", cx);
    harness.click("review-again", cx);
    assert!(opens(&harness).is_empty());
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 1 PR?");
    let last = shown.rows[0].lines.last();
    assert_eq!(last, Some(&opens_a_new_pr(API_IS_MERGED)));
}

#[gpui::test]
fn a_close_during_the_push_says_the_same(cx: &mut TestAppContext) {
    let harness = open(closed_during_the_push(), cx);
    says_what_happened_during_the_push(&harness, PullRequestEnd::Closed, "closed", cx);
    harness.click("cancel-the-push", cx);
    assert!(card(&harness, cx).is_none() && opens(&harness).is_empty());
    assert!(harness.is_on_screen("push-changes", cx));
}

#[gpui::test]
fn several_commits_in_no_pr_are_counted(cx: &mut TestAppContext) {
    let mut state = merged_during_the_push();
    state.draft.repos[API].new_commits = 3;
    let harness = open(state, cx);
    let note = "Your 3 commits are on tako/retry, but in no PR. Review again to open a new one.";
    assert_eq!(told(&harness, cx).notes, [note]);
}

#[gpui::test]
fn a_merge_you_didnt_see_isnt_pushed(cx: &mut TestAppContext) {
    an_end_you_didnt_see_isnt_pushed(one_merged_and_one_open(), cx);
}

fn api_stops_at(done: SendStep, ended: Option<PullRequestEnd>) -> PullRequests {
    let mut state = changes_that_dont_push();
    state.draft.revision = 10;
    let failed = state.draft.repos[SYNC_SERVICE].failed.take();
    let api = &mut state.draft.repos[API];
    api.ended = ended;
    api.is_as_tako_left_it = true;
    api.new_commits = 1;
    api.failed = failed;
    state.progress = vec![RepoProgress {
        worktree: api.worktree.clone(),
        had_a_pull_request: true,
        had_ended: ended.is_some(),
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
    hear(
        &harness,
        &api_stops_at(SendStep::Commit, Some(PullRequestEnd::Merged)),
        cx,
    );
    harness.click("push-try-again", cx);
    assert_eq!(opens(&harness).len(), 1);
    reviewed(&harness, cx);
}

#[gpui::test]
fn try_again_in_a_new_app_asks_before_a_new_pr_after_a_merge(cx: &mut TestAppContext) {
    let mut state = api_stops_at(SendStep::Push, Some(PullRequestEnd::Merged));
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
    let mut state = api_stops_at(SendStep::Push, Some(PullRequestEnd::Merged));
    let mut sync = state.progress[0].clone();
    sync.worktree = worktree("sync-service");
    state.progress.push(sync);
    let api = state.draft.repos[API].failed.take();
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.failed = api.map(|mut failed| {
        failed.step = SendStep::Open;
        failed
    });
    sync.ended = Some(PullRequestEnd::Merged);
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

fn all_ended(harness: &Harness, how: &str, cx: &mut TestAppContext) {
    let now = jiff::Timestamp::now().to_string();
    let changed = json!({
        "session": session(),
        "state": "done",
        "waits_for": null,
        "pull_requests_ended": {"how": how, "at": now},
    });
    harness
        .takod
        .notify_app(method::SESSION_STATE, Some(changed));
    cx.run_until_parked();
}

fn all_open_until(how: PullRequestEnd) -> PullRequests {
    let mut state = all_open();
    for repo in &mut state.draft.repos {
        repo.ended = Some(how);
    }
    state
}

#[gpui::test]
fn the_sidebar_says_when_every_pr_is_merged(cx: &mut TestAppContext) {
    let harness = open(all_open(), cx);
    assert_eq!(in_the_sidebar(cx).unwrap().tone, Tone::Ready);
    hear(&harness, &all_open_until(PullRequestEnd::Merged), cx);
    all_ended(&harness, "merged", cx);
    assert_in_the_sidebar(Tone::Past, "Merged · today", cx);
    let mut new_work = all_open_until(PullRequestEnd::Merged);
    new_work.draft.repos[API].files_to_commit = vec!["routes/sync.ts".to_string()];
    hear(&harness, &new_work, cx);
    assert_in_the_sidebar(Tone::Working, "Changes to push", cx);
}

#[gpui::test]
fn the_sidebar_says_merged_after_the_worktrees_are_gone(cx: &mut TestAppContext) {
    let harness = open(all_merged(), cx);
    all_ended(&harness, "merged", cx);
    assert_in_the_sidebar(Tone::Past, "Merged · today", cx);
    for state in [one_merged_with_no_pr(), some_merged_with_no_pr()] {
        hear(&harness, &state, cx);
        assert_in_the_sidebar(Tone::Past, "Merged · today", cx);
    }
}

#[gpui::test]
fn the_sidebar_says_when_every_pr_is_closed(cx: &mut TestAppContext) {
    let harness = open(all_open_until(PullRequestEnd::Closed), cx);
    all_ended(&harness, "closed", cx);
    assert_in_the_sidebar(Tone::Past, "PR closed", cx);
}

#[gpui::test]
fn a_session_you_havent_opened_says_that_its_prs_are_merged(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, three_repos(), true);
    assert_eq!(in_the_sidebar(cx), None);
    all_ended(&harness, "merged", cx);
    assert_in_the_sidebar(Tone::Past, "Merged · today", cx);
}
