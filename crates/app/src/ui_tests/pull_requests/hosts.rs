use tako_protocol::ask::ErrorAskResult;
use tako_protocol::git_host::{HostNotReadyData, NotReadyReason};
use tako_protocol::types::SessionId;
use tako_protocol::worktree::GitFailedData;

use super::*;
use crate::pull_requests::card::{PushState, Review, ReviewLine, RowHead};
use crate::session_status::Tone;

fn why_web_cant_be_in(review: &Review) -> (String, String) {
    let web = &review.rows[WEB_APP];
    assert!(!web.included);
    assert_eq!(web.head, RowHead::CantBeIn);
    match web.lines.as_slice() {
        [ReviewLine::CantBeIn { why, act }] => (why.clone(), act.label()),
        other => panic!("{other:?} shows"),
    }
}

fn assert_asks(
    harness: &Harness,
    title: &str,
    notes: &[&str],
    buttons: &[&str],
    cx: &mut TestAppContext,
) {
    let told = told(harness, cx);
    assert_eq!(told.title, title);
    assert_eq!(told.notes, notes);
    assert_eq!(labels(&told), buttons);
    assert!(opens(harness).is_empty());
}

fn asks_about_web(harness: &Harness, cx: &mut TestAppContext) {
    let notes = [
        "web's remote is on this host. tako can't tell if it's GitHub or GitLab.",
        "With Something else, tako opens no PRs for web.",
    ];
    let answers = ["GitHub Enterprise", "GitLab", "Something else", "Cancel"];
    assert_asks(harness, "What runs git.example.com?", &notes, &answers, cx);
}

fn hosts_set(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::GIT_HOST_SET)
}

fn web_runs_on(host_type: &str) -> Value {
    json!({"folder": worktree("web"), "host_type": host_type})
}

#[gpui::test]
fn a_host_tako_doesnt_know_asks_before_the_review_card(cx: &mut TestAppContext) {
    let harness = review(on_an_unknown_host(), cx);
    asks_about_web(&harness, cx);
    harness.click("host-is-gitlab", cx);
    assert_eq!(hosts_set(&harness), [web_runs_on("gitlab")]);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 3 PRs?");
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn something_else_leaves_the_repo_out_until_you_change_it(cx: &mut TestAppContext) {
    let harness = review(on_an_unknown_host(), cx);
    harness.click("host-is-other", cx);
    assert_eq!(hosts_set(&harness), [web_runs_on("other")]);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 2 PRs?");
    assert_eq!(shown.push_state, PushState::Ready);
    let expected = ("tako opens no PRs on git.example.com.", "Change");
    let (why, link) = why_web_cant_be_in(&shown);
    assert_eq!((why.as_str(), link.as_str()), expected);
    harness.click("include-web", cx);
    assert!(edits(&harness).is_empty());
    harness.click("can-be-in", cx);
    asks_about_web(&harness, cx);
    harness.click("host-is-github", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 3 PRs?");
    assert_eq!(shown.push_state, PushState::Ready);
}

#[gpui::test]
fn a_host_that_doesnt_save_says_why_and_asks_again(cx: &mut TestAppContext) {
    let harness = review(on_an_unknown_host(), cx);
    let error = RpcError::internal("The disk is full.");
    harness.takod.fail_with(method::GIT_HOST_SET, error.clone());
    harness.click("host-is-gitlab", cx);
    asks_about_web(&harness, cx);
    assert!(trouble(&harness, cx).unwrap().contains(&error.message));
}

#[gpui::test]
fn a_repo_with_no_remote_can_stay_out(cx: &mut TestAppContext) {
    let harness = review(with_no_remote(), cx);
    let note = "Add one in git, then try again. Or open PRs only for the other 2 repos.";
    let buttons = ["Try again", "Leave out web", "Cancel"];
    assert_asks(&harness, "web has no remote", &[note], &buttons, cx);
    harness.click("leave-out-the-repo", cx);
    assert_eq!(edits(&harness), [included("web", false)]);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 2 PRs?");
    let (why, link) = why_web_cant_be_in(&shown);
    let expected = ("It has no remote.", "Try again");
    assert_eq!((why.as_str(), link.as_str()), expected);
    harness.click("push-and-open", cx);
    assert_eq!(told(&harness, cx).title, "Opening 2 PRs…");
}

#[gpui::test]
fn the_only_repo_with_no_remote_cant_stay_out(cx: &mut TestAppContext) {
    let mut state = with_no_remote();
    state.draft.repos.drain(..WEB_APP);
    let harness = review(state, cx);
    let note = "Add one in git, then try again.";
    let buttons = ["Try again", "Cancel"];
    assert_asks(&harness, "web has no remote", &[note], &buttons, cx);
}

fn cancel_closes_the_question(state: PullRequests, cx: &mut TestAppContext) {
    let harness = review(state, cx);
    harness.click("cancel-the-push", cx);
    assert_eq!(card(&harness, cx), None);
    assert!(harness.is_on_screen("open-prs", cx));
    let summary = harness.window(cx).read_with(cx, |workspace, cx| {
        let view = workspace.session_view().read(cx);
        view.summary().read(cx).text(cx)
    });
    assert_eq!(summary.unwrap(), sample().draft.summary);
    assert!(hosts_set(&harness).is_empty() && edits(&harness).is_empty());
    assert!(opens(&harness).is_empty());
    harness.click("open-prs", cx);
    assert!(matches!(card(&harness, cx), Some(Card::Told(_))));
}

#[gpui::test]
fn cancel_on_an_unknown_host_pushes_nothing_and_keeps_the_summary(cx: &mut TestAppContext) {
    cancel_closes_the_question(on_an_unknown_host(), cx);
}

#[gpui::test]
fn cancel_on_a_missing_remote_pushes_nothing_and_keeps_the_summary(cx: &mut TestAppContext) {
    cancel_closes_the_question(with_no_remote(), cx);
}

#[gpui::test]
fn try_again_with_a_new_remote_shows_the_review_card(cx: &mut TestAppContext) {
    let harness = review(with_no_remote(), cx);
    let mut fixed = sample();
    fixed.draft.revision = 2;
    harness.takod.set_pull_requests(fixed);
    harness.click("push-try-again", cx);
    assert_eq!(reviewed(&harness, cx).title, "Push and open 3 PRs?");
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn a_repo_you_left_out_comes_back_with_its_remote(cx: &mut TestAppContext) {
    let harness = review(left_out_with_no_remote(), cx);
    harness.click("can-be-in", cx);
    assert!(edits(&harness).is_empty());
    let mut fixed = sample();
    fixed.draft.revision = 2;
    fixed.draft.repos[WEB_APP].included = false;
    harness.takod.set_pull_requests(fixed);
    harness.click("can-be-in", cx);
    assert_eq!(edits(&harness), [included("web", true)]);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 3 PRs?");
    assert_eq!(shown.push_state, PushState::Ready);
}

#[gpui::test]
fn a_look_for_a_remote_doesnt_hide_another_change(cx: &mut TestAppContext) {
    let harness = review(left_out_with_no_remote(), cx);
    let mut fixed = newer_changes();
    fixed.draft.repos[WEB_APP].included = false;
    harness.takod.set_pull_requests(fixed);
    harness.click("can-be-in", cx);
    let shown = reviewed(&harness, cx);
    let expected = "sync-service changed after you looked at it. Look again before you push.";
    assert_eq!(shown.reason.as_deref(), Some(expected));
    assert_eq!(shown.push_state, PushState::AfterAnotherLook);
}

#[gpui::test]
fn gh_that_doesnt_work_stops_you_before_the_review_card(cx: &mut TestAppContext) {
    let harness = open(sample(), cx);
    harness.takod.fail_with(method::GIT_HOST_CHECK, gh_fails());
    harness.click("open-prs", cx);
    let note = "Nothing was pushed, and no PR opened.";
    let buttons = ["Try again", "Ask an agent"];
    assert_asks(
        &harness,
        "gh couldn't check your GitHub login",
        &[note],
        &buttons,
        cx,
    );
    let asked = ErrorAskResult {
        session: SessionId("retry".to_string()),
        shown: true,
        removed: 0,
    };
    harness.takod.set_reply(method::ERROR_ASK, asked);
    harness.click("push-ask-an-agent", cx);
    let output =
        "gh auth status\nerror connecting to api.github.com\ncheck your internet connection";
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(sent[0]["shown"]["output"], output);
}

#[gpui::test]
fn each_host_is_checked_once(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    let checked = harness.takod.sent(method::GIT_HOST_CHECK);
    assert_eq!(checked, [json!({"folder": worktree("api")})]);
}

fn review_while_signed_out(harness: &Harness, cx: &mut TestAppContext) {
    let signed_out = not_ready(NotReadyReason::SignedOut);
    harness.takod.fail_with(method::GIT_HOST_CHECK, signed_out);
    cx.update(|cx| {
        shell::connection(cx).update(cx, |connection, cx| {
            connection.review_the_push(session(), cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(told(harness, cx).title, "gh isn't signed in to github.com");
    harness.takod.answer_again(method::GIT_HOST_CHECK);
}

#[gpui::test]
fn an_older_approval_doesnt_answer_a_new_question(cx: &mut TestAppContext) {
    let harness = refused(gh_fails(), cx);
    harness.takod.answer_again(method::PULL_REQUEST_OPEN);
    review_while_signed_out(&harness, cx);
    harness.click("push-try-again", cx);
    assert_eq!(reviewed(&harness, cx).title, "Push and open 3 PRs?");
    assert_eq!(opens(&harness).len(), 1);
}

#[gpui::test]
fn a_question_before_the_card_opens_nothing_even_when_all_is_pushed(cx: &mut TestAppContext) {
    let harness = open(second_pr_fails(), cx);
    review_while_signed_out(&harness, cx);
    harness.click("push-try-again", cx);
    reviewed(&harness, cx);
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn a_remote_that_goes_away_after_the_review_card_asks_too(cx: &mut TestAppContext) {
    let gone = HostNotReadyData {
        reason: NotReadyReason::NoRemote,
        repo: Some(sample().draft.repos[WEB_APP].repo.clone()),
        host: None,
        host_type: None,
        base_remote: None,
        remotes: Vec::new(),
        output: None,
    };
    let harness = refused(RpcError::host_not_ready(gone), cx);
    assert_eq!(told(&harness, cx).title, "web has no remote");
}

#[gpui::test]
fn a_push_that_fails_shows_how_far_it_got(cx: &mut TestAppContext) {
    let harness = open(push_fails(), cx);
    let note = "No PR opened. Try again goes on from sync-service.";
    let buttons = ["Try again", "Ask an agent"];
    assert_asks(
        &harness,
        "tako couldn't push sync-service",
        &[note],
        &buttons,
        cx,
    );
    let expected = StatusLine {
        tone: Tone::Failed,
        text: "Push failed".to_string(),
    };
    assert_eq!(in_the_sidebar(cx), Some(expected));
    assert_eq!(trouble(&harness, cx), None);
    assert!(harness.is_on_screen("push-repos", cx) && harness.is_on_screen("push-output", cx));
}

#[gpui::test]
fn a_repo_on_no_git_host_can_stay_out(cx: &mut TestAppContext) {
    let harness = review(on_no_git_host(), cx);
    let notes = [
        "origin is a folder on your Mac: ~/backup/web.git",
        "Change it in git, then try again. Or open PRs only for the other 2 repos.",
    ];
    let buttons = ["Try again", "Leave out web", "Cancel"];
    let title = "web's remote isn't on a git host";
    assert_asks(&harness, title, &notes, &buttons, cx);
    harness.click("leave-out-the-repo", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.title, "Push and open 2 PRs?");
    let (why, link) = why_web_cant_be_in(&shown);
    let expected = ("Its remote isn't on a git host.", "Try again");
    assert_eq!((why.as_str(), link.as_str()), expected);
    harness.click("can-be-in", cx);
    assert!(!reviewed(&harness, cx).rows[WEB_APP].included);
    harness.takod.set_pull_requests(newer(sample()));
    harness.click("can-be-in", cx);
    assert_eq!(reviewed(&harness, cx).title, "Push and open 3 PRs?");
}

fn git_cant_read_web() -> RpcError {
    RpcError::git_failed(GitFailedData {
        command: Some("git status".to_string()),
        exit: Some(128),
        output: "fatal: index file corrupt".to_string(),
        repo: Some(sample().draft.repos[WEB_APP].repo.clone()),
    })
}

fn assert_says_it_couldnt_read_web(harness: &Harness, cx: &mut TestAppContext) {
    let note = "Nothing was pushed, and no PR opened.";
    let buttons = ["Try again", "Ask an agent", "Cancel"];
    assert_asks(harness, "tako couldn't read web", &[note], &buttons, cx);
    let output = Block::Output {
        first: Some("git status".to_string()),
        rest: "fatal: index file corrupt".to_string(),
    };
    assert_eq!(told(harness, cx).blocks, [output]);
    assert_eq!(trouble(harness, cx), None);
}

#[gpui::test]
fn a_repo_git_cant_read_says_so_until_it_works(cx: &mut TestAppContext) {
    let harness = open(sample(), cx);
    harness
        .takod
        .fail_with(method::PULL_REQUEST_GET, git_cant_read_web());
    harness.click("open-prs", cx);
    assert_says_it_couldnt_read_web(&harness, cx);
    harness.takod.answer_again(method::PULL_REQUEST_GET);
    harness.click("push-try-again", cx);
    assert_eq!(reviewed(&harness, cx).title, "Push and open 3 PRs?");
}

#[gpui::test]
fn a_host_check_git_cant_do_stops_before_the_card(cx: &mut TestAppContext) {
    let harness = open(sample(), cx);
    harness
        .takod
        .fail_with(method::GIT_HOST_CHECK, git_cant_read_web());
    harness.click("open-prs", cx);
    assert_says_it_couldnt_read_web(&harness, cx);
    harness.click("cancel-the-push", cx);
    assert_eq!(card(&harness, cx), None);
}

#[gpui::test]
fn a_gitlab_row_says_merge_request_once(cx: &mut TestAppContext) {
    let shown = reviewed(&review(web_is_on_gitlab(), cx), cx);
    let says_it = |row: usize| {
        let line = "Opens a pull request (merge request) on gitlab.com".to_string();
        shown.rows[row]
            .lines
            .contains(&ReviewLine::OpensAMergeRequest(line))
    };
    assert!(!says_it(0) && says_it(1));
}

#[gpui::test]
fn a_token_in_a_plain_text_file_shows_once_per_host(cx: &mut TestAppContext) {
    let harness = open(sample(), cx);
    harness.takod.keep_tokens_in_plain_text();
    harness.click("open-prs", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!(shown.push_state, PushState::Ready);
    let token = &shown.plain_text_tokens[0];
    assert_eq!(shown.plain_text_tokens.len(), 1);
    assert_eq!(
        (token.cli.as_str(), token.host.as_str()),
        ("gh", "github.com")
    );
    harness.click("copy-the-sign-in", cx);
    let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
    assert_eq!(copied.as_deref(), Some("gh auth login"));
    harness.click("cancel-the-push", cx);
    harness.click("open-prs", cx);
    assert!(reviewed(&harness, cx).plain_text_tokens.is_empty());
}
