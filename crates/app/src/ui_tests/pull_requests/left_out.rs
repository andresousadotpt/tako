use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::{FailedStepReason, SendStep};
use tako_testkit::{sample_failed_step, sample_opened};

use super::*;
use crate::pull_requests::card::{PushState, ReviewLine, RowHead};
use crate::pull_requests::flow::PushFlow;

const LINKS: &str = "The PRs of api and sync-service get a link to this one.";

fn open_1_more(state: PullRequests, cx: &mut TestAppContext) -> Harness {
    let harness = open(state, cx);
    harness.click("open-more-prs", cx);
    harness
}

fn asks_about_web_only(harness: &Harness, cx: &mut TestAppContext) {
    let lines = [
        ReviewLine::Branch("tako/retry → acme/web main".to_string()),
        ReviewLine::Files("2 files to commit: src/Banner.tsx and 1 more".to_string()),
    ];
    asks_about_web_with(&lines, harness, cx);
}

fn asks_about_web_with(lines: &[ReviewLine], harness: &Harness, cx: &mut TestAppContext) {
    let shown = reviewed(harness, cx);
    assert_eq!(shown.title, "Push and open 1 PR?");
    assert_eq!(
        (shown.push.as_str(), shown.push_state),
        ("Push and open 1 PR", PushState::Ready)
    );
    assert_eq!(shown.notes, [LINKS]);
    assert!(shown.hooks_are_off);
    let [web] = shown.rows.as_slice() else {
        panic!("{:?} show", shown.rows);
    };
    assert!(web.included);
    assert_eq!(web.head, RowHead::Title);
    assert_eq!(web.lines, lines);
}

fn shows_web_left_out(harness: &Harness, cx: &mut TestAppContext) {
    let shown = reviewed(harness, cx);
    assert_eq!(shown.title, "Push changes to 1 PR?");
    assert_eq!(
        (shown.push.as_str(), shown.push_state),
        ("Push changes", PushState::Ready)
    );
    assert!(shown.notes.is_empty() && shown.hooks_are_off);
    let [sync, web] = shown.rows.as_slice() else {
        panic!("{:?} show", shown.rows);
    };
    assert_eq!((sync.head, web.head), (RowHead::Name, RowHead::Name));
    assert!(sync.included && !web.included);
    assert_eq!(web.lines, [ReviewLine::LeftOut]);
}

fn the_run(cx: &mut TestAppContext) -> PullRequests {
    cx.update(|cx| {
        let connection = shell::connection(cx).read(cx);
        let latest = connection.push_flow(&session()).and_then(PushFlow::latest);
        latest.expect("the app knows the pull requests").clone()
    })
}

fn repos_in_the_run(cx: &mut TestAppContext) -> Vec<PathBuf> {
    let progress = the_run(cx).progress.into_iter();
    progress.map(|repo| repo.worktree).collect()
}

#[gpui::test]
fn a_repo_you_left_out_keeps_a_button(cx: &mut TestAppContext) {
    let harness = open(web_is_left_out(), cx);
    assert!(harness.is_on_screen("open-more-prs", cx));
    assert!(!harness.is_on_screen("push-changes", cx));
    assert!(!harness.is_on_screen("open-prs", cx));
    assert!(!harness.is_on_screen("pr-summary", cx));
    assert_in_the_sidebar(Tone::Ready, "PR ready · +57 −4", cx);
}

#[gpui::test]
fn a_repo_that_cant_open_a_pr_gets_no_button(cx: &mut TestAppContext) {
    let mut state = web_is_left_out();
    state.draft.repos[WEB_APP].host_type = Some(HostType::Other);
    let harness = open(state, cx);
    assert!(!harness.is_on_screen("open-more-prs", cx));
}

#[gpui::test]
fn open_1_more_pr_asks_first_and_opens_only_that_one(cx: &mut TestAppContext) {
    let harness = open_1_more(web_is_left_out(), cx);
    asks_about_web_only(&harness, cx);
    assert_in_the_sidebar(Tone::Working, "1 PR to approve", cx);
    assert!(opens(&harness).is_empty());
    harness.click("push-and-open", cx);
    assert_eq!(opens(&harness).len(), 1);
    assert_eq!(repos_in_the_run(cx), [worktree("web")]);
    let running = told(&harness, cx);
    assert_eq!(running.title, "Opening 1 PR…");
    assert_eq!(rows_of(&running).len(), 1);
    assert_in_the_sidebar(Tone::Quiet, "Opening 1 PR…", cx);
    assert!(harness.is_on_screen("open-more-prs", cx));
    assert!(!harness.is_on_screen("pr-summary", cx));
}

#[gpui::test]
fn the_button_goes_away_once_the_pr_is_open(cx: &mut TestAppContext) {
    let harness = open_1_more(web_is_left_out(), cx);
    harness.click("push-and-open", cx);
    let mut state = the_run(cx);
    state.sending = false;
    let web = &mut state.draft.repos[WEB_APP];
    web.files_to_commit.clear();
    web.is_pushed = true;
    state.pull_requests.push(sample_opened(web, 431));
    hear(&harness, &state, cx);
    assert_eq!(card(&harness, cx), None);
    assert!(!harness.is_on_screen("open-more-prs", cx));
}

#[gpui::test]
fn cancel_leaves_the_repo_out_again(cx: &mut TestAppContext) {
    let harness = open_1_more(web_is_left_out(), cx);
    harness.click("cancel-the-push", cx);
    assert_eq!(card(&harness, cx), None);
    assert_eq!(
        edits(&harness),
        [included("web", true), included("web", false)]
    );
    assert!(harness.is_on_screen("open-more-prs", cx));
    assert!(opens(&harness).is_empty());
    hear(&harness, &later(changes_with_web_left_out()), cx);
    harness.click("push-changes", cx);
    shows_web_left_out(&harness, cx);
}

fn later(mut state: PullRequests) -> PullRequests {
    state.draft.revision += 10;
    state
}

#[gpui::test]
fn push_changes_shows_the_repo_as_a_row_you_can_check(cx: &mut TestAppContext) {
    let harness = open(changes_with_web_left_out(), cx);
    assert!(!harness.is_on_screen("open-more-prs", cx));
    assert_in_the_sidebar(Tone::Working, "Changes to push", cx);
    harness.click("push-changes", cx);
    shows_web_left_out(&harness, cx);
    harness.click("push-and-open", cx);
    assert_eq!(repos_in_the_run(cx), [worktree("sync-service")]);
}

#[gpui::test]
fn a_repo_you_check_gets_a_pr_with_the_push(cx: &mut TestAppContext) {
    let harness = review_changes(changes_with_web_left_out(), cx);
    harness.click("include-web", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push changes to 1 PR and open 1 new PR?");
    assert_eq!(
        (shown.push.as_str(), shown.push_state),
        ("Push and open 1 PR", PushState::Ready)
    );
    let note = "The box is the commit message, and the title of the new PR.";
    assert_eq!(shown.notes, [note]);
    let heads: Vec<RowHead> = shown.rows.iter().map(|row| row.head).collect();
    assert_eq!(heads, [RowHead::Name, RowHead::Title]);
    assert!(harness.is_on_screen("pr-title-web", cx));
    assert!(harness.is_on_screen("push-changes", cx));
    assert_in_the_sidebar(Tone::Working, "Changes to push", cx);
    assert!(opens(&harness).is_empty());
    harness.click("push-and-open", cx);
    let both = [worktree("sync-service"), worktree("web")];
    assert_eq!(repos_in_the_run(cx), both);
    assert_eq!(told(&harness, cx).title, "Opening 1 PR…");
}

#[gpui::test]
fn a_repo_you_uncheck_again_stays_out(cx: &mut TestAppContext) {
    let harness = review_changes(changes_with_web_left_out(), cx);
    harness.click("include-web", cx);
    harness.click("include-web", cx);
    shows_web_left_out(&harness, cx);
}

#[gpui::test]
fn with_nothing_checked_there_is_nothing_to_push(cx: &mut TestAppContext) {
    let harness = open_1_more(web_is_left_out(), cx);
    harness.click("include-web", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open PRs?");
    assert_eq!(shown.reason.as_deref(), Some("Check at least one repo."));
    assert_eq!(shown.push_state, PushState::Off);
    assert!(shown.notes.is_empty());
}

#[gpui::test]
fn two_repos_you_left_out_open_together(cx: &mut TestAppContext) {
    let mut state = web_is_left_out();
    state.pull_requests.truncate(1);
    let sync = &mut state.draft.repos[SYNC_SERVICE];
    sync.included = false;
    sync.is_pushed = false;
    let harness = open_1_more(state, cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 2 PRs?");
    assert_eq!(shown.notes, ["The PR of api gets a link to these."]);
}

#[gpui::test]
fn changes_you_didnt_see_in_the_repo_ask_you_to_look(cx: &mut TestAppContext) {
    let harness = review_changes(changes_with_web_left_out(), cx);
    let mut newer = later(changes_with_web_left_out());
    newer.draft.repos[WEB_APP].worktree_revision += 1;
    hear(&harness, &newer, cx);
    assert_eq!(reviewed(&harness, cx).push_state, PushState::Ready);
    harness.click("include-web", cx);
    let shown = reviewed(&harness, cx);
    let look = "web changed after you looked at it. Look again before you push.";
    assert_eq!(shown.reason.as_deref(), Some(look));
    assert_eq!(shown.push_state, PushState::AfterAnotherLook);
}

fn web_stops(step: SendStep, reason: FailedStepReason, cx: &mut TestAppContext) -> PullRequests {
    let mut state = the_run(cx);
    state.sending = false;
    state.draft.repos[WEB_APP].failed = Some(sample_failed_step(step, reason, "error"));
    state
}

#[gpui::test]
fn a_push_that_fails_is_only_about_that_repo(cx: &mut TestAppContext) {
    let harness = open_1_more(web_is_left_out(), cx);
    harness.click("push-and-open", cx);
    let stopped = web_stops(SendStep::Push, FailedStepReason::Command, cx);
    hear(&harness, &stopped, cx);
    let shown = told(&harness, cx);
    assert_eq!(shown.title, "tako couldn't push web");
    let note = "Nothing was pushed. Try again goes on from web.";
    assert_eq!(shown.notes, [note]);
    assert_eq!(rows_of(&shown), [(RepoMark::Failed, said("Not pushed"))]);
}

#[gpui::test]
fn review_again_asks_about_the_same_repo(cx: &mut TestAppContext) {
    let harness = open_1_more(web_is_left_out(), cx);
    harness.click("push-and-open", cx);
    let stopped = web_stops(SendStep::Commit, FailedStepReason::Changed, cx);
    hear(&harness, &stopped, cx);
    harness.click("review-again", cx);
    asks_about_web_only(&harness, cx);
    assert_eq!(opens(&harness).len(), 1);
}

#[gpui::test]
fn a_failure_you_left_out_doesnt_come_back(cx: &mut TestAppContext) {
    let mut state = web_is_left_out();
    let failed = sample_failed_step(SendStep::Push, FailedStepReason::Command, "error");
    state.draft.repos[WEB_APP].failed = Some(failed);
    let harness = open(state, cx);
    assert_eq!(card(&harness, cx), None);
    assert!(harness.is_on_screen("open-more-prs", cx));
}

fn web_on_an_unknown_host() -> PullRequests {
    let mut state = web_is_left_out();
    let web = &mut state.draft.repos[WEB_APP];
    web.host = Some("git.example.com".to_string());
    web.push_to = Some("git.example.com/acme/web".to_string());
    web.host_type = None;
    state
}

#[gpui::test]
fn an_unknown_host_asks_before_the_card(cx: &mut TestAppContext) {
    let harness = open_1_more(web_on_an_unknown_host(), cx);
    assert_eq!(told(&harness, cx).title, "What runs git.example.com?");
    harness.click("cancel-the-push", cx);
    assert_eq!(edits(&harness).last(), Some(&included("web", false)));
    harness.click("open-more-prs", cx);
    harness.click("host-is-gitlab", cx);
    let merge_request = "Opens a pull request (merge request) on git.example.com";
    let lines = [
        ReviewLine::Branch("tako/retry → acme/web main".to_string()),
        ReviewLine::OpensAMergeRequest(merge_request.to_string()),
        ReviewLine::Files("2 files to commit: src/Banner.tsx and 1 more".to_string()),
    ];
    asks_about_web_with(&lines, &harness, cx);
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn something_else_keeps_the_row_so_you_can_change_it(cx: &mut TestAppContext) {
    let harness = open_1_more(web_on_an_unknown_host(), cx);
    harness.click("host-is-other", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.push_state, PushState::Off);
    assert_eq!(shown.rows[0].head, RowHead::CantBeIn);
    harness.click("cancel-the-push", cx);
    assert!(!harness.is_on_screen("open-more-prs", cx));
}
