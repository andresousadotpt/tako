use tako_protocol::git_host::{HostNotReadyData, NotReadyReason};

use crate::pull_requests::card::{Block, PushState, Review, ReviewLine};
use crate::session_status::Tone;

use super::*;

fn reviewed(harness: &Harness, cx: &mut TestAppContext) -> Review {
    match card(harness, cx) {
        Some(Card::Review(review)) => review,
        other => panic!("{other:?} shows"),
    }
}

fn reason(state: PullRequests, cx: &mut TestAppContext) -> Option<String> {
    let harness = review(state, cx);
    let review = reviewed(&harness, cx);
    assert_eq!(review.push_state, PushState::Off);
    harness.click("push-and-open", cx);
    assert!(opens(&harness).is_empty());
    review.reason
}

fn warnings(review: &Review, repo: usize) -> Vec<String> {
    let lines = review.rows[repo].lines.iter();
    lines
        .filter_map(|line| match line {
            ReviewLine::Warning(text) | ReviewLine::LargeFiles(text) => Some(text.clone()),
            ReviewLine::Elsewhere { goes_to, not } => Some(format!("{goes_to} {not}")),
            _ => None,
        })
        .collect()
}

fn line(tone: Tone, text: &str) -> Option<StatusLine> {
    Some(StatusLine {
        tone,
        text: text.to_string(),
    })
}

struct Expected {
    title: &'static str,
    note: Option<&'static str>,
    buttons: &'static [&'static str],
    sidebar: Option<(Tone, &'static str)>,
}

fn assert_shows(harness: &Harness, expected: Expected, cx: &mut TestAppContext) {
    let told = told(harness, cx);
    assert_eq!(told.title, expected.title);
    assert_eq!(told.notes.join("\n"), expected.note.unwrap_or_default());
    assert_eq!(labels(&told), expected.buttons);
    let sidebar = expected.sidebar.and_then(|(tone, text)| line(tone, text));
    assert_eq!(in_the_sidebar(cx), sidebar);
    assert!(harness.is_on_screen("push-card", cx));
}

#[gpui::test]
fn the_review_card_says_what_goes_where(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    let review = reviewed(&harness, cx);
    assert_eq!(review.title, "Push and open 3 PRs?");
    assert_eq!(review.push_state, PushState::Ready);
    assert!(review.hooks_are_off && review.reason.is_none());
    let sync = [
        ReviewLine::Branch("tako/retry → acme/sync-service main".to_string()),
        ReviewLine::Files("5 files to commit: src/sync/client.ts and 4 more".to_string()),
        ReviewLine::Warning("1 commit of yours isn't on main yet".to_string()),
    ];
    assert_eq!(review.rows[SYNC_SERVICE].lines, sync);
    let approve = line(Tone::Working, "3 PRs to approve");
    assert_eq!(in_the_sidebar(cx), approve);
    for selector in ["pr-title-api", "pr-title-sync-service", "pr-title-web"] {
        assert!(harness.is_on_screen(selector, cx));
    }
}

#[gpui::test]
fn hidden_characters_show_in_a_file_and_a_branch(cx: &mut TestAppContext) {
    let harness = review(with_hidden_characters(), cx);
    let review = reviewed(&harness, cx);
    let shown = [
        ReviewLine::Branch("tako/re<U+200B>try → acme/sync-service main".to_string()),
        ReviewLine::Files("5 files to commit: src/sync/cli<U+3164>ent.ts and 4 more".to_string()),
    ];
    assert_eq!(review.rows[SYNC_SERVICE].lines[..2], shown);
}

#[gpui::test]
fn output_shows_hidden_characters_and_an_agent_gets_it_as_it_is(cx: &mut TestAppContext) {
    let harness = open(commit_fails_on_hidden_characters(), cx);
    let told = told(&harness, cx);
    let output = Block::Output {
        first: Some("git com<U+200B>mit".to_string()),
        rest: "error: bad path\nfatal: src/cli<U+3164>ent.ts".to_string(),
    };
    assert_eq!(told.blocks, [output]);
    let ask = told.buttons.into_iter().find_map(|act| match act {
        Act::AskAnAgent { output, .. } => Some(output),
        _ => None,
    });
    assert_eq!(
        ask.as_deref(),
        Some("git com\u{200b}mit\nerror: bad path\nfatal: src/cli\u{3164}ent.ts")
    );
}

#[gpui::test]
fn the_last_line_of_the_output_shows_hidden_characters(cx: &mut TestAppContext) {
    let mut state = second_pr_fails();
    for repo in &mut state.draft.repos {
        if let Some(failed) = &mut repo.failed {
            failed.output = "HTTP 422\nbad ti\u{200b}tle".to_string();
        }
    }
    let harness = open(state, cx);
    let rows = rows_of(&told(&harness, cx));
    let shown = RepoState::Output("bad ti<U+200B>tle".to_string());
    assert!(rows.contains(&(RepoMark::Failed, shown)));
}

#[gpui::test]
fn the_card_says_when_a_push_goes_somewhere_else(cx: &mut TestAppContext) {
    let project = review(to_another_project(), cx);
    let expected = "The branch goes to your-name/sync-service, not acme/sync-service";
    let shown = reviewed(&project, cx);
    assert_eq!(warnings(&shown, SYNC_SERVICE)[0], expected);
    assert_eq!(shown.push_state, PushState::Ready);
}

#[gpui::test]
fn the_card_says_when_a_push_goes_to_another_host(cx: &mut TestAppContext) {
    let host = review(to_another_host(), cx);
    let expected = "The branch goes to git.example.com/acme/web, not github.com/acme/web";
    let shown = reviewed(&host, cx);
    assert_eq!(warnings(&shown, WEB_APP), [expected]);
    assert_eq!(shown.push_state, PushState::Ready);
}

#[gpui::test]
fn the_card_says_where_large_files_go_and_you_can_still_push(cx: &mut TestAppContext) {
    let harness = review(large_files(), cx);
    let shown = reviewed(&harness, cx);
    let expected = "Its large files (Git LFS) go to lfs.example.com/acme/sync-service";
    assert_eq!(warnings(&shown, SYNC_SERVICE), [expected]);
    assert_eq!(shown.push_state, PushState::Ready);
    assert!(harness.is_on_screen("large-files", cx));
}

#[gpui::test]
fn you_can_push_when_tako_cant_tell_the_large_files_server(cx: &mut TestAppContext) {
    let harness = review(large_files_somewhere(), cx);
    let shown = reviewed(&harness, cx);
    let expected = "tako can't tell which server gets its large files (Git LFS)";
    assert_eq!(warnings(&shown, SYNC_SERVICE), [expected]);
    assert_eq!(shown.push_state, PushState::Ready);
}

#[gpui::test]
fn without_a_summary_you_cant_push(cx: &mut TestAppContext) {
    let expected = "Write the PR summary first. It goes into every PR.";
    assert_eq!(reason(no_summary(), cx).as_deref(), Some(expected));
}

#[gpui::test]
fn without_a_repo_you_cant_push(cx: &mut TestAppContext) {
    let expected = "Check at least one repo.";
    assert_eq!(reason(no_repo_is_checked(), cx).as_deref(), Some(expected));
}

#[gpui::test]
fn on_another_branch_you_cant_push(cx: &mut TestAppContext) {
    let expected =
        "sync-service's worktree isn't on tako/retry. Switch it back, or uncheck sync-service.";
    assert_eq!(reason(on_another_branch(), cx).as_deref(), Some(expected));
}

#[gpui::test]
fn with_several_push_urls_you_cant_push(cx: &mut TestAppContext) {
    let expected =
        "sync-service has more than one push URL. Keep one in git, or uncheck sync-service.";
    assert_eq!(reason(several_push_urls(), cx).as_deref(), Some(expected));
}

#[gpui::test]
fn while_an_arm_works_you_cant_push(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    let working = json!({"arm": "writer"});
    harness
        .takod
        .notify_app(method::ARM_TURN_STARTED, Some(working));
    cx.run_until_parked();
    let shown = reviewed(&harness, cx);
    let expected = "Writer is working in sync-service. Wait until it's done, or stop it.";
    assert_eq!(shown.reason.as_deref(), Some(expected));
    harness.click("push-and-open", cx);
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn newer_changes_ask_you_to_look_again(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    hear(&harness, &newer_changes(), cx);
    let shown = reviewed(&harness, cx);
    let expected = "sync-service changed after you looked at it. Look again before you push.";
    assert_eq!(shown.reason.as_deref(), Some(expected));
    assert_eq!(shown.push_state, PushState::AfterAnotherLook);
    harness.click("show-the-changes", cx);
    let shown = reviewed(&harness, cx);
    assert_eq!((shown.reason, shown.push_state), (None, PushState::Ready));
}

#[gpui::test]
fn without_system_integrity_protection_you_cant_change_or_push(cx: &mut TestAppContext) {
    let harness = review(sample(), cx);
    let off = RpcError::system_protection_is_off_for_pushes();
    harness.takod.fail_with(method::PULL_REQUEST_EDIT, off);
    harness.click("include-web", cx);
    let shown = reviewed(&harness, cx);
    let expected = "Pushes need System Integrity Protection, and it's off on this Mac. Without it, tako can't tell its own app from another program. Turn it on in macOS Recovery.";
    assert_eq!(shown.reason.as_deref(), Some(expected));
    assert!(shown.is_off && shown.push_state == PushState::Off);
    let sent = edits(&harness).len();
    harness.click("include-api", cx);
    harness.click("push-and-open", cx);
    assert_eq!((edits(&harness).len(), opens(&harness).len()), (sent, 0));
    harness.click("push-card-link", cx);
    let address = cx.opened_url().unwrap();
    assert!(address.starts_with("https://developer.apple.com/"));
}

#[gpui::test]
fn without_gh_the_card_says_how_to_install_it(cx: &mut TestAppContext) {
    let harness = refused(not_ready(NotReadyReason::CliMissing), cx);
    let expected = Expected {
        title: "tako needs gh to open pull requests on GitHub",
        note: Some("Install it, then try again. Your summary is saved."),
        buttons: &["Try again"],
        sidebar: None,
    };
    assert_shows(&harness, expected, cx);
    harness.click("push-card-link", cx);
    let address = cx.opened_url();
    assert_eq!(
        address.as_deref(),
        Some("https://github.com/cli/cli#installation")
    );
}

#[gpui::test]
fn when_gh_is_signed_out_you_can_copy_the_command(cx: &mut TestAppContext) {
    let harness = refused(not_ready(NotReadyReason::SignedOut), cx);
    let expected = Expected {
        title: "gh isn't signed in to github.com",
        note: Some("Run this in a terminal, then try again. Your summary is saved."),
        buttons: &["Try again"],
        sidebar: None,
    };
    assert_shows(&harness, expected, cx);
    harness.click("copy-the-command", cx);
    let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
    assert_eq!(copied.as_deref(), Some("gh auth login"));
}

#[gpui::test]
fn you_copy_the_command_as_it_is(cx: &mut TestAppContext) {
    let error = RpcError::host_not_ready(HostNotReadyData {
        host: Some("git\u{200b}.example.com".to_string()),
        ..not_ready(NotReadyReason::SignedOut).data_as().unwrap()
    });
    let harness = refused(error, cx);
    harness.click("copy-the-command", cx);
    let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
    assert!(copied.unwrap().ends_with(" git\u{200b}.example.com"));
}

#[gpui::test]
fn a_possible_secret_stops_the_push(cx: &mut TestAppContext) {
    let harness = refused(one_possible_secret(), cx);
    let expected = Expected {
        title: "Possible secret in sync-service",
        note: Some("Nothing was committed or pushed. Remove it, or push if it isn't a secret."),
        buttons: &["Cancel", "Push anyway"],
        sidebar: Some((Tone::Working, "Possible secret")),
    };
    assert_shows(&harness, expected, cx);
}

#[gpui::test]
fn several_possible_secrets_show_in_one_card(cx: &mut TestAppContext) {
    let harness = refused(three_possible_secrets(), cx);
    let expected = Expected {
        title: "3 possible secrets in 2 repos",
        note: Some("Nothing was committed or pushed. Remove them, or push if they aren't secrets."),
        buttons: &["Cancel", "Push anyway"],
        sidebar: Some((Tone::Working, "3 possible secrets")),
    };
    assert_shows(&harness, expected, cx);
}

#[gpui::test]
fn while_it_runs_each_repo_shows_its_step(cx: &mut TestAppContext) {
    let harness = open(pushing(), cx);
    let expected = Expected {
        title: "Opening 3 PRs…",
        note: Some("No PR opens until all 3 branches are pushed."),
        buttons: &[],
        sidebar: Some((Tone::Quiet, "Opening 3 PRs…")),
    };
    assert_shows(&harness, expected, cx);
}

#[gpui::test]
fn a_change_before_the_commit_stops_the_push(cx: &mut TestAppContext) {
    let harness = open(changed_before_the_commit(), cx);
    let expected = Expected {
        title: "sync-service changed after you looked at it",
        note: Some(
            "Nothing was pushed, and no PR opened. Look at the new changes, then approve them.",
        ),
        buttons: &["Show the changes", "Review again"],
        sidebar: Some((Tone::Failed, "Changed since you looked")),
    };
    assert_shows(&harness, expected, cx);
    harness.click("review-again", cx);
    assert!(matches!(card(&harness, cx), Some(Card::Review(_))));
}

#[gpui::test]
fn a_commit_that_fails_shows_what_git_said(cx: &mut TestAppContext) {
    let harness = open(commit_fails(), cx);
    let expected = Expected {
        title: "tako couldn't commit in sync-service",
        note: Some("Nothing was pushed, and no PR opened."),
        buttons: &["Ask an agent", "Try again"],
        sidebar: Some((Tone::Failed, "Commit failed")),
    };
    assert_shows(&harness, expected, cx);
}

#[gpui::test]
fn a_secret_in_the_new_commit_stops_the_push(cx: &mut TestAppContext) {
    let harness = open(secret_in_the_new_commit(), cx);
    let expected = Expected {
        title: "Possible secret in sync-service's new commit",
        note: Some("Nothing was pushed. Take it out of the commit, or push if it isn't a secret."),
        buttons: &["Cancel", "Push anyway"],
        sidebar: Some((Tone::Working, "Possible secret")),
    };
    assert_shows(&harness, expected, cx);
}

#[gpui::test]
fn a_push_url_that_changed_shows_both_places(cx: &mut TestAppContext) {
    let harness = open(push_url_changed(), cx);
    let expected = Expected {
        title: "sync-service's push URL changed after you looked at it",
        note: Some("Nothing went to the new URL, and no PR opened. An arm may have changed it."),
        buttons: &["Review again", "Ask an agent"],
        sidebar: Some((Tone::Failed, "Changed since you looked")),
    };
    assert_shows(&harness, expected, cx);
    assert!(harness.is_on_screen("push-places", cx));
    hear(&harness, &to_a_new_push_url(), cx);
    harness.click("open-prs", cx);
    let shown = reviewed(&harness, cx);
    let place =
        "The branch goes to git.example.com/acme/sync-service, not github.com/acme/sync-service";
    assert_eq!(warnings(&shown, SYNC_SERVICE)[0], place);
}

#[gpui::test]
fn a_large_files_server_that_changed_shows_both_places(cx: &mut TestAppContext) {
    let harness = open(large_files_server_changed(), cx);
    let expected = Expected {
        title: "sync-service's Git LFS server changed after you looked at it",
        note: Some("Nothing went to the new server, and no PR opened. An arm may have changed it."),
        buttons: &["Review again", "Ask an agent"],
        sidebar: Some((Tone::Failed, "Changed since you looked")),
    };
    assert_shows(&harness, expected, cx);
}

#[gpui::test]
fn a_rejected_push_says_tako_never_forces_one(cx: &mut TestAppContext) {
    let harness = open(push_rejected(), cx);
    let expected = Expected {
        title: "Someone else pushed to tako/retry in sync-service",
        note: Some("tako never forces a push. api is pushed, web isn't yet, and no PR opened."),
        buttons: &["Ask an agent", "Try again"],
        sidebar: Some((Tone::Failed, "Push rejected")),
    };
    assert_shows(&harness, expected, cx);
}

#[gpui::test]
fn a_pull_request_that_didnt_open_links_the_open_ones(cx: &mut TestAppContext) {
    let harness = open(second_pr_fails(), cx);
    let expected = Expected {
        title: "sync-service's PR didn't open",
        note: Some("All 3 branches are pushed. Try again goes on from sync-service."),
        buttons: &["Try again", "Ask an agent"],
        sidebar: Some((Tone::Failed, "1 of 3 PRs open")),
    };
    assert_shows(&harness, expected, cx);
    harness.click("open-pull-request-github.com/acme/api", cx);
    let address = cx.opened_url();
    assert_eq!(
        address.as_deref(),
        Some("https://github.com/acme/api/pull/212")
    );
}

#[gpui::test]
fn missing_links_can_be_added_again(cx: &mut TestAppContext) {
    let harness = open(cant_link(), cx);
    let expected = Expected {
        title: "The PRs are open, but the links are missing",
        note: Some(
            "tako couldn't add the links to sync-service's PR. Try again adds only the links.",
        ),
        buttons: &["Try again", "Ask an agent"],
        sidebar: Some((Tone::Asking, "Links missing")),
    };
    assert_shows(&harness, expected, cx);
}

#[gpui::test]
fn a_url_tako_cant_read_has_no_try_again(cx: &mut TestAppContext) {
    let harness = open(cant_read_the_url(), cx);
    let expected = Expected {
        title: "The PRs are open, but the links are missing",
        note: Some("tako can't read the URL of sync-service's PR, so it can't link it."),
        buttons: &["Ask an agent"],
        sidebar: Some((Tone::Asking, "Links missing")),
    };
    assert_shows(&harness, expected, cx);
}

#[gpui::test]
fn a_large_files_server_tako_couldnt_tell_shows_only_the_new_place(cx: &mut TestAppContext) {
    let mut state = large_files_server_changed();
    let failed = state.draft.repos[SYNC_SERVICE].failed.as_mut().unwrap();
    failed.push_change.as_mut().unwrap().you_saw = None;
    let harness = open(state, cx);
    let places = Block::Places {
        you_saw: None,
        now: Some("Now      files.example.com/acme/sync-service".to_string()),
    };
    assert_eq!(told(&harness, cx).blocks[1], places);
    harness.click("review-again", cx);
    assert!(opens(&harness).is_empty());
}

#[gpui::test]
fn a_large_files_server_tako_cant_tell_now_shows_only_the_old_place(cx: &mut TestAppContext) {
    let mut state = large_files_server_changed();
    let failed = state.draft.repos[SYNC_SERVICE].failed.as_mut().unwrap();
    failed.push_change.as_mut().unwrap().now.clear();
    let harness = open(state, cx);
    let places = Block::Places {
        you_saw: Some("You saw  lfs.example.com/acme/sync-service".to_string()),
        now: None,
    };
    assert_eq!(told(&harness, cx).blocks[1], places);
    assert!(opens(&harness).is_empty());
}
