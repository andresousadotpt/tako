use tako_protocol::ask::ErrorAskResult;
use tako_protocol::git_host::NotReadyReason;
use tako_protocol::pull_request::{
    CantOpenData, CantOpenReason, DraftRepo, FailedStepReason, RepoProgress, SendStep,
};
use tako_protocol::types::SessionId;
use tako_testkit::sample_failed_step;

use super::*;

fn is_reviewing(harness: &Harness, cx: &mut TestAppContext) -> bool {
    matches!(card(harness, cx), Some(Card::Review(_)))
}

fn end_a_turn(harness: &Harness, cx: &mut TestAppContext) {
    let writer = json!({"arm": "writer", "stop_reason": "end_turn"});
    for moment in [method::ARM_TURN_STARTED, method::ARM_TURN_ENDED] {
        harness.takod.notify_app(moment, Some(writer.clone()));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn open_prs_only_opens_the_review_card(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    assert!(is_reviewing(&harness, cx));
    assert!(opens(&harness).is_empty());
    harness.click("cancel-the-push", cx);
    assert_eq!(card(&harness, cx), None);
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn push_and_open_sends_the_revision_the_card_shows(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    harness.click("push-and-open", cx);
    let expected = json!({"session": "retry", "revision": 1, "passed_secrets": []});
    assert_eq!(opens(&harness), [expected]);
    assert_eq!(told(&harness, cx).title, "Opening 3 PRs…");
}

#[gpui::test]
fn a_repo_you_uncheck_stays_out(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    harness.click("include-web", cx);
    assert_eq!(edits(&harness), [included("web", false)]);
    harness.click("push-and-open", cx);
    assert_eq!(opens(&harness)[0]["revision"], 2);
    assert_eq!(told(&harness, cx).title, "Opening 2 PRs…");
}

#[gpui::test]
fn a_title_you_just_typed_goes_out_with_the_push(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    harness.click("pr-title-web", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-a");
    type_text(&harness, "Say when it retries", cx);
    assert!(edits(&harness).is_empty());
    harness.click("push-and-open", cx);
    let title = json!({
        "kind": "title",
        "worktree": worktree("web"),
        "title": "Say when it retries",
    });
    assert_eq!(edits(&harness), [title]);
    assert_eq!(opens(&harness)[0]["revision"], 2);
}

#[gpui::test]
fn a_change_you_didnt_see_isnt_pushed(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    let mut changed = newer_changes();
    changed.draft.revision = 1;
    harness.takod.set_pull_requests(changed);
    harness.click("pr-title-web", cx);
    type_text(&harness, "!", cx);
    harness.click("push-and-open", cx);
    assert!(opens(&harness).is_empty());
    assert!(is_reviewing(&harness, cx));
}

#[gpui::test]
fn the_card_waits_for_the_summary_you_just_typed(cx: &mut TestAppContext) {
    let harness = open(no_summary(), cx);
    harness.click("pr-summary-box", cx);
    type_text(&harness, "Retry writes", cx);
    harness.click("open-prs", cx);
    assert_eq!(edits(&harness).len(), 1);
    harness.click("push-and-open", cx);
    assert_eq!(opens(&harness).len(), 1);
}

#[gpui::test]
fn push_anyway_sends_only_the_secrets_it_showed(cx: &mut TestAppContext) {
    let harness = refused(three_possible_secrets(), cx);
    harness.takod.answer_again(method::PULL_REQUEST_OPEN);
    harness.click("push-anyway", cx);
    let sent = opens(&harness);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0]["passed_secrets"], json!([]));
    let shown = json!(["one", "src/sync/config.ts", "src/lib/api.ts"]);
    assert_eq!(sent[1]["passed_secrets"], shown);
}

#[gpui::test]
fn cancel_on_a_possible_secret_pushes_nothing(cx: &mut TestAppContext) {
    let harness = refused(one_possible_secret(), cx);
    harness.click("cancel-the-push", cx);
    assert_eq!(card(&harness, cx), None);
    assert_eq!(opens(&harness).len(), 1);
}

#[gpui::test]
fn try_again_goes_on_with_what_you_approved(cx: &mut TestAppContext) {
    let harness = refused(not_ready(NotReadyReason::SignedOut), cx);
    harness.takod.answer_again(method::PULL_REQUEST_OPEN);
    harness.click("push-try-again", cx);
    assert_eq!(opens(&harness).len(), 2);
    assert_eq!(told(&harness, cx).title, "Opening 3 PRs…");
}

#[gpui::test]
fn try_again_after_new_changes_shows_the_review_card(cx: &mut TestAppContext) {
    let harness = refused(not_ready(NotReadyReason::SignedOut), cx);
    harness.takod.answer_again(method::PULL_REQUEST_OPEN);
    harness.takod.set_pull_requests(newer_changes());
    harness.click("push-try-again", cx);
    assert_eq!(opens(&harness).len(), 1);
    assert!(is_reviewing(&harness, cx));
}

#[gpui::test]
fn push_anyway_after_an_arm_worked_shows_the_review_card(cx: &mut TestAppContext) {
    let harness = refused(one_possible_secret(), cx);
    harness.takod.answer_again(method::PULL_REQUEST_OPEN);
    end_a_turn(&harness, cx);
    harness.click("push-anyway", cx);
    assert_eq!(opens(&harness).len(), 1);
    assert!(is_reviewing(&harness, cx));
}

fn rejected_after_the_commits() -> PullRequests {
    let mut state = push_rejected();
    for repo in &mut state.draft.repos {
        repo.worktree_revision += 1;
        repo.files_to_commit.clear();
        repo.is_as_tako_left_it = true;
    }
    let committed = |repo: &DraftRepo| RepoProgress {
        worktree: repo.worktree.clone(),
        doing: None,
        done: Some(SendStep::Commit),
    };
    state.progress = state.draft.repos.iter().map(committed).collect();
    state.draft.revision = 10;
    state
}

fn someone_commits(state: &mut PullRequests) {
    let repo = &mut state.draft.repos[SYNC_SERVICE];
    repo.worktree_revision += 1;
    repo.is_as_tako_left_it = false;
}

fn push_and_hear(state: &PullRequests, cx: &mut TestAppContext) -> Harness {
    let harness = review(sample(), cx);
    harness.click("push-and-open", cx);
    hear(&harness, state, cx);
    harness
}

#[gpui::test]
fn try_again_after_a_rejected_push_goes_on_with_takos_commits(cx: &mut TestAppContext) {
    let harness = push_and_hear(&rejected_after_the_commits(), cx);
    harness.click("push-try-again", cx);
    assert_eq!(opens(&harness).len(), 2);
}

#[gpui::test]
fn try_again_doesnt_push_a_commit_you_didnt_see(cx: &mut TestAppContext) {
    let mut state = rejected_after_the_commits();
    let harness = push_and_hear(&state, cx);
    state.draft.revision += 1;
    someone_commits(&mut state);
    hear(&harness, &state, cx);
    harness.click("push-try-again", cx);
    assert_eq!(opens(&harness).len(), 1);
    assert!(is_reviewing(&harness, cx));
}

#[gpui::test]
fn try_again_doesnt_push_a_commit_that_came_right_after_takos(cx: &mut TestAppContext) {
    let mut state = rejected_after_the_commits();
    someone_commits(&mut state);
    let harness = push_and_hear(&state, cx);
    harness.click("push-try-again", cx);
    assert_eq!(opens(&harness).len(), 1);
    assert!(is_reviewing(&harness, cx));
}

#[gpui::test]
fn try_again_in_a_new_app_shows_the_review_card_first(cx: &mut TestAppContext) {
    let harness = open(commit_fails(), cx);
    harness.click("push-try-again", cx);
    assert!(opens(&harness).is_empty());
    assert!(is_reviewing(&harness, cx));
}

#[gpui::test]
fn try_again_opens_the_rest_once_every_branch_is_pushed(cx: &mut TestAppContext) {
    let harness = open(second_pr_fails(), cx);
    harness.click("push-try-again", cx);
    assert_eq!(opens(&harness).len(), 1);
}

#[gpui::test]
fn no_mode_answers_the_card(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    for mode in ["accept_edits", "auto_review", "full_access"] {
        let changed = session_in_mode(mode);
        harness
            .takod
            .notify_app(method::SESSION_CHANGED, Some(changed));
        cx.run_until_parked();
    }
    assert!(is_reviewing(&harness, cx));
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn enter_in_the_composer_doesnt_answer_the_card(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    harness.click("composer-input", cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "enter cmd-enter");
    cx.run_until_parked();
    assert!(is_reviewing(&harness, cx));
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn ask_an_agent_sends_the_push_that_failed(cx: &mut TestAppContext) {
    let harness = open(push_rejected(), cx);
    let asked = ErrorAskResult {
        session: SessionId("retry".to_string()),
        shown: true,
        removed: 0,
    };
    harness.takod.set_reply(method::ERROR_ASK, asked);
    harness.click("push-ask-an-agent", cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    let source = json!({
        "kind": "push",
        "session": "retry",
        "worktree": worktree("sync-service"),
    });
    assert_eq!(sent[0]["source"], source);
    let output = "git push origin tako/retry\n! [rejected] tako/retry (non-fast-forward)";
    assert_eq!(sent[0]["shown"]["output"], output);
}

fn without_a_mockup(error: RpcError, cx: &mut TestAppContext) {
    let message = error.message.clone();
    let harness = refused(error, cx);
    assert!(trouble(&harness, cx).unwrap().contains(&message));
    assert!(harness.is_on_screen("push-error", cx));
    assert!(is_reviewing(&harness, cx));
    assert_eq!(opens(&harness).len(), 1);
}

#[gpui::test]
fn a_host_problem_with_no_mockup_shows_what_takod_said(cx: &mut TestAppContext) {
    without_a_mockup(not_ready(NotReadyReason::NoRemote), cx);
}

#[gpui::test]
fn a_host_tako_doesnt_know_shows_what_takod_said(cx: &mut TestAppContext) {
    without_a_mockup(not_ready(NotReadyReason::UnknownHost), cx);
}

#[gpui::test]
fn another_kind_of_host_shows_what_takod_said(cx: &mut TestAppContext) {
    without_a_mockup(not_ready(NotReadyReason::OtherHost), cx);
}

#[gpui::test]
fn a_cli_that_fails_shows_what_takod_said(cx: &mut TestAppContext) {
    without_a_mockup(not_ready(NotReadyReason::CliFailed), cx);
}

#[gpui::test]
fn a_git_error_shows_what_takod_said(cx: &mut TestAppContext) {
    let failed = tako_protocol::worktree::GitFailedData {
        command: Some("git status".to_string()),
        repo: None,
        exit: Some(128),
        output: "fatal: bad object HEAD".to_string(),
    };
    without_a_mockup(RpcError::git_failed(failed), cx);
}

#[gpui::test]
fn a_push_that_fails_with_a_command_shows_its_output(cx: &mut TestAppContext) {
    let output = "ssh: connect to host github.com: Operation timed out";
    let mut state = sample();
    let step = sample_failed_step(SendStep::Push, FailedStepReason::Command, output);
    state.draft.repos[SYNC_SERVICE].failed = Some(step);
    let harness = open(state, cx);
    assert_eq!(card(&harness, cx), None);
    assert_eq!(trouble(&harness, cx).as_deref(), Some(output));
    assert!(harness.is_on_screen("push-error", cx));
    harness.click("open-prs", cx);
    assert!(is_reviewing(&harness, cx));
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn a_stale_revision_keeps_the_review_card(cx: &mut TestAppContext) {
    let stale = RpcError::cant_open(CantOpenData::because(CantOpenReason::Revision));
    let harness = review(sample(), cx);
    harness.takod.fail_with(method::PULL_REQUEST_OPEN, stale);
    harness.takod.set_pull_requests(newer_changes());
    harness.click("push-and-open", cx);
    assert!(is_reviewing(&harness, cx));
    harness.click("push-and-open", cx);
    assert!(is_reviewing(&harness, cx));
    assert!(harness.is_on_screen("show-the-changes", cx));
}
