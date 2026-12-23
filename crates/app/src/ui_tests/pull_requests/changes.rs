use tako_protocol::pull_request::SendStep;

use super::*;
use crate::pull_requests::card::{
    Block, PushState, RepoMark, RepoState, Review, ReviewLine, RowHead, ToldTone,
};
use crate::session_status::Tone;

const MESSAGE: &str = "Return 409 when the key was used before";

fn review_changes(state: PullRequests, cx: &mut TestAppContext) -> Harness {
    let harness = open(state, cx);
    harness.click("push-changes", cx);
    harness
}

fn reviewed(harness: &Harness, cx: &mut TestAppContext) -> Review {
    match card(harness, cx) {
        Some(Card::Review(review)) => review,
        other => panic!("{other:?} shows"),
    }
}

fn assert_in_the_sidebar(tone: Tone, text: &str, cx: &mut TestAppContext) {
    let expected = StatusLine {
        tone,
        text: text.to_string(),
    };
    assert_eq!(in_the_sidebar(cx), Some(expected));
}

fn rows_of(told: &Told) -> Vec<(RepoMark, RepoState)> {
    let rows = told.blocks.iter().find_map(|block| match block {
        Block::Repos(rows) => Some(rows),
        _ => None,
    });
    let rows = rows.expect("the card shows repos").iter();
    rows.map(|row| (row.mark, row.state.clone())).collect()
}

fn said(text: &str) -> RepoState {
    RepoState::Said(text.to_string())
}

#[gpui::test]
fn new_work_shows_push_changes_and_no_summary(cx: &mut TestAppContext) {
    let harness = open(changes_to_push(), cx);
    assert!(harness.is_on_screen("push-changes", cx));
    assert!(!harness.is_on_screen("open-prs", cx));
    assert!(!harness.is_on_screen("pr-summary", cx));
    assert_in_the_sidebar(Tone::Working, "Changes to push", cx);
}

#[gpui::test]
fn open_prs_with_nothing_new_are_ready(cx: &mut TestAppContext) {
    let harness = open(all_open(), cx);
    assert!(!harness.is_on_screen("push-changes", cx));
    assert_in_the_sidebar(Tone::Ready, "PR ready · +80 −5", cx);
}

#[gpui::test]
fn the_card_says_what_goes_into_which_pr(cx: &mut TestAppContext) {
    let harness = review_changes(changes_to_push(), cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 2 PRs?");
    assert_eq!(
        (shown.push.as_str(), shown.push_state),
        ("Push changes", PushState::Ready)
    );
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
        ReviewLine::GoesInto("Goes into #212".to_string()),
    ];
    assert_eq!(api.lines, expected);
    let expected = [
        ReviewLine::Branch("tako/retry → acme/sync-service main".to_string()),
        ReviewLine::NewCommits("2 new commits".to_string()),
        ReviewLine::GoesInto("Goes into #88".to_string()),
    ];
    assert_eq!(sync.lines, expected);
    let notes = [
        "The box is the commit message. Each PR keeps its own title and text.",
        "web has nothing new.",
    ];
    assert_eq!(shown.notes, notes);
    assert!(shown.hooks_are_off);
    assert_in_the_sidebar(Tone::Working, "Changes to push", cx);
    assert!(opens(&harness).is_empty());
    harness.click("cancel-the-push", cx);
    assert_eq!(card(&harness, cx), None);
}

#[gpui::test]
fn a_change_needs_a_commit_message(cx: &mut TestAppContext) {
    let harness = review_changes(changes_with_no_message(), cx);
    let shown = reviewed(&harness, cx);
    let expected = "Write a commit message for api, or uncheck api.";
    assert_eq!(shown.reason.as_deref(), Some(expected));
    assert_eq!(shown.push_state, PushState::Off);
    harness.click("push-and-open", cx);
    assert!(opens(&harness).is_empty());
    harness.click("commit-message-api", cx);
    type_text(&harness, MESSAGE, cx);
    assert_eq!(reviewed(&harness, cx).push_state, PushState::Ready);
    harness.click("push-and-open", cx);
    let sent = json!({"kind": "commit_message", "worktree": worktree("api"), "text": MESSAGE});
    assert_eq!(edits(&harness), [sent]);
    assert_eq!(opens(&harness).len(), 1);
    assert_eq!(told(&harness, cx).title, "Pushing changes to 2 PRs…");
}

#[gpui::test]
fn a_repo_you_uncheck_needs_no_message(cx: &mut TestAppContext) {
    let harness = review_changes(changes_with_no_message(), cx);
    harness.click("include-api", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 1 PR?");
    assert_eq!(shown.push_state, PushState::Ready);
    assert_eq!(shown.rows.len(), 2);
    harness.click("include-sync-service", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.reason.as_deref(), Some("Check at least one repo."));
    assert_eq!(shown.push_state, PushState::Off);
}

#[gpui::test]
fn changes_need_no_summary(cx: &mut TestAppContext) {
    let mut state = changes_to_push();
    state.draft.summary.clear();
    let harness = review_changes(state, cx);
    assert_eq!(reviewed(&harness, cx).push_state, PushState::Ready);
}

#[gpui::test]
fn a_repo_with_nothing_new_and_no_remote_doesnt_stop_the_push(cx: &mut TestAppContext) {
    let mut state = changes_to_push();
    state.draft.repos[WEB_APP].has_remote = false;
    let harness = review_changes(state, cx);
    assert_eq!(reviewed(&harness, cx).push_state, PushState::Ready);
}

fn with_two_messages() -> PullRequests {
    let mut state = changes_to_push();
    let web = &mut state.draft.repos[WEB_APP];
    web.files_to_commit = vec!["src/components/SyncBanner.tsx".to_string()];
    web.commit_message = "Say when it retries".to_string();
    state
}

fn push_after_a_silent_change(change: impl FnOnce(&mut PullRequests), cx: &mut TestAppContext) {
    let harness = review_changes(with_two_messages(), cx);
    let mut changed = with_two_messages();
    change(&mut changed);
    harness.takod.set_pull_requests(changed);
    harness.click("commit-message-web", cx);
    type_text(&harness, "!", cx);
    harness.click("push-and-open", cx);
    assert!(opens(&harness).is_empty());
    reviewed(&harness, cx);
}

#[gpui::test]
fn work_you_didnt_see_isnt_pushed(cx: &mut TestAppContext) {
    let new_commit = |state: &mut PullRequests| {
        state.draft.repos[SYNC_SERVICE].worktree_revision += 1;
    };
    push_after_a_silent_change(new_commit, cx);
}

#[gpui::test]
fn a_commit_message_you_didnt_see_isnt_used(cx: &mut TestAppContext) {
    let new_message = |state: &mut PullRequests| {
        state.draft.repos[API].commit_message = "Another message".to_string();
    };
    push_after_a_silent_change(new_message, cx);
}

#[gpui::test]
fn new_work_in_a_repo_that_had_none_asks_you_to_look(cx: &mut TestAppContext) {
    let harness = review_changes(changes_to_push(), cx);
    let mut state = changes_to_push();
    state.draft.revision += 1;
    let web = &mut state.draft.repos[WEB_APP];
    web.worktree_revision += 1;
    web.new_commits = 1;
    hear(&harness, &state, cx);
    let shown = reviewed(&harness, cx);
    let expected = "web changed after you looked at it. Look again before you push.";
    assert_eq!(shown.reason.as_deref(), Some(expected));
    assert_eq!(shown.push_state, PushState::AfterAnotherLook);
}

fn after_takos_commit(is_as_tako_left_it: bool) -> PullRequests {
    let mut state = changes_that_dont_push();
    state.draft.revision = 10;
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.worktree_revision += 1;
    sync.is_as_tako_left_it = is_as_tako_left_it;
    state
}

fn try_again_after(stopped: &PullRequests, cx: &mut TestAppContext) -> Harness {
    let harness = review_changes(changes_to_push(), cx);
    harness.click("push-and-open", cx);
    assert_eq!(opens(&harness).len(), 1);
    hear(&harness, stopped, cx);
    harness.click("push-try-again", cx);
    harness
}

#[gpui::test]
fn try_again_goes_on_with_the_changes_you_approved(cx: &mut TestAppContext) {
    let harness = try_again_after(&after_takos_commit(true), cx);
    assert_eq!(opens(&harness).len(), 2);
}

#[gpui::test]
fn try_again_doesnt_push_new_work_you_didnt_see(cx: &mut TestAppContext) {
    let harness = try_again_after(&after_takos_commit(false), cx);
    assert_eq!(opens(&harness).len(), 1);
    reviewed(&harness, cx);
}

#[gpui::test]
fn while_it_runs_each_repo_shows_its_push(cx: &mut TestAppContext) {
    let mut state = pushing_changes();
    let harness = open(state.clone(), cx);
    let shown = told(&harness, cx);
    assert_eq!(
        (shown.tone, shown.title.as_str()),
        (ToldTone::Working, "Pushing changes to 2 PRs…")
    );
    assert_eq!(
        shown.notes,
        ["Each PR gets the new work when its branch is pushed."]
    );
    let expected = [
        (RepoMark::Done, said("Pushed")),
        (RepoMark::Working, said("Pushing…")),
    ];
    assert_eq!(rows_of(&shown), expected);
    assert!(harness.is_on_screen("push-changes", cx));
    assert_in_the_sidebar(Tone::Quiet, "Pushing changes…", cx);
    state.progress[1].done = Some(SendStep::Push);
    state.progress[1].doing = None;
    state.progress[0].doing = Some(SendStep::Open);
    hear(&harness, &state, cx);
    let all_pushed = [
        (RepoMark::Done, said("Pushed")),
        (RepoMark::Done, said("Pushed")),
    ];
    assert_eq!(rows_of(&told(&harness, cx)), all_pushed);
}

#[gpui::test]
fn a_push_of_changes_that_fails_shows_only_its_repos(cx: &mut TestAppContext) {
    let harness = open(changes_that_dont_push(), cx);
    let shown = told(&harness, cx);
    assert_eq!(shown.title, "tako couldn't push sync-service");
    assert_eq!(shown.notes, ["Try again goes on from sync-service."]);
    let expected = [
        (RepoMark::Done, said("Pushed")),
        (RepoMark::Failed, said("Not pushed")),
    ];
    assert_eq!(rows_of(&shown), expected);
    assert_in_the_sidebar(Tone::Failed, "Push failed", cx);
    assert!(harness.is_on_screen("push-changes", cx));
}

#[gpui::test]
fn a_question_about_changes_says_only_that_nothing_was_pushed(cx: &mut TestAppContext) {
    let harness = open(changes_to_push(), cx);
    harness.takod.fail_with(method::GIT_HOST_CHECK, gh_fails());
    harness.click("push-changes", cx);
    assert_eq!(told(&harness, cx).notes, ["Nothing was pushed."]);
}

#[gpui::test]
fn a_repo_with_no_pr_yet_keeps_open_prs(cx: &mut TestAppContext) {
    let mut state = changes_with_no_message();
    state.pull_requests.truncate(2);
    let harness = review(state, cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 3 PRs?");
    let heads: Vec<RowHead> = shown.rows.iter().map(|row| row.head).collect();
    assert_eq!(
        heads,
        [RowHead::CommitMessage, RowHead::Name, RowHead::Title]
    );
    let expected = "Write a commit message for api, or uncheck api.";
    assert_eq!(shown.reason.as_deref(), Some(expected));
}

#[gpui::test]
fn a_repo_with_no_pr_that_you_uncheck_stays_on_the_card(cx: &mut TestAppContext) {
    let mut state = changes_to_push();
    state.pull_requests.truncate(2);
    let harness = review(state, cx);
    harness.click("include-web", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 2 PRs?");
    assert_eq!(shown.rows.len(), 3);
    harness.click("include-web", cx);
    assert_eq!(reviewed(&harness, cx).title, "Push and open 3 PRs?");
}
