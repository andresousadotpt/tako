use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::worktree::GitFailedData;
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::{API_FOLDER, Harness, ready_agent, session};

const WORKTREE: &str = "/tako/sessions/api/pull-request";
const HEAD: &str = "their-pull-request";
const BAND: &str = "their-new-commits";
const TRY_AGAIN: &str = "read-it-again";
const STATES: [&str; 5] = [
    HEAD,
    "getting-the-pull-request",
    "needs-its-folder",
    "cli-signed-out",
    "cant-open-the-pull-request",
];

fn session_with(reading: &Value) -> Value {
    json!({
        "session": "api",
        "folders": [API_FOLDER],
        "repos": [{"repo": "github.com/acme/sync-service", "folder": API_FOLDER}],
        "mode": "ask",
        "model": null,
        "arms": [],
        "pull_request": {
            "link": {
                "host_type": "github",
                "host": "github.com",
                "project": "acme/sync-service",
                "number": 88,
            },
            "reading": reading,
        },
    })
}

fn done(new_commits: u32) -> Value {
    done_with(new_commits, false)
}

fn done_with(new_commits: u32, commits_replaced: bool) -> Value {
    json!({
        "kind": "done",
        "pull_request": {
            "worktree": WORKTREE,
            "title": "Sync writes\u{202e} now retry",
            "author": "maya",
            "base": "main",
            "branch": "fix/retry",
            "ended": null,
            "new_commits": new_commits,
            "commits_replaced": commits_replaced,
        },
    })
}

fn worktree() -> Value {
    json!({
        "worktree": WORKTREE,
        "session": "api",
        "repo": "github.com/acme/sync-service",
        "arms": [],
        "branch": "fix/retry",
        "base": "a",
        "head": "b",
        "files": [{
            "path": "a.ts",
            "old_path": null,
            "status": "modified",
            "added": 2,
            "removed": 1,
            "uncommitted": false,
            "revision": 1,
        }],
        "more_files": 0,
        "revision": 1,
        "watching": "pull_request",
        "read_at": "2026-12-21T12:04:00Z",
    })
}

fn takod_that_reads(reading: &Value, worktrees: &[Value]) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(method::SESSION_GET, session_with(reading));
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": worktrees}));
    takod
}

fn open(reading: &Value, worktrees: &[Value], cx: &mut TestAppContext) -> Harness {
    let takod = takod_that_reads(reading, worktrees);
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    harness
}

fn stopped(reading: &Value, cx: &mut TestAppContext) -> Harness {
    open(reading, &[], cx)
}

fn change(harness: &Harness, reading: &Value, cx: &mut TestAppContext) {
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(session_with(reading)));
    cx.run_until_parked();
}

fn assert_shows(harness: &Harness, state: &str, cx: &mut TestAppContext) {
    for other in STATES {
        assert_eq!(harness.is_on_screen(other, cx), other == state, "{other}");
    }
}

fn placeholder(harness: &Harness, cx: &mut TestAppContext) -> String {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            view.composer_placeholder().to_string()
        })
        .unwrap()
}

#[gpui::test]
fn the_head_goes_above_the_story_and_not_above_the_files(cx: &mut TestAppContext) {
    let harness = open(&done(0), &[worktree()], cx);
    assert_shows(&harness, HEAD, cx);
    assert!(!harness.is_on_screen(BAND, cx));
    harness.click("files-tab", cx);
    assert!(!harness.is_on_screen(HEAD, cx));
    harness.click("diff-tab", cx);
    assert!(harness.is_on_screen(HEAD, cx));
    assert_eq!(placeholder(&harness, cx), "Ask about this pull request…");
}

#[gpui::test]
fn the_story_shows_once_takod_has_read_it(cx: &mut TestAppContext) {
    let harness = stopped(&json!({"kind": "loading"}), cx);
    assert_shows(&harness, "getting-the-pull-request", cx);
    harness.click("files-tab", cx);
    assert_shows(&harness, "getting-the-pull-request", cx);
    harness.click("diff-tab", cx);
    change(&harness, &done(0), cx);
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(worktree()));
    cx.run_until_parked();
    assert_shows(&harness, HEAD, cx);
    assert!(harness.is_on_screen("file-/tako/sessions/api/pull-request/a.ts", cx));
}

#[gpui::test]
fn the_link_opens_the_pull_request_on_its_host(cx: &mut TestAppContext) {
    let harness = open(&done(0), &[worktree()], cx);
    harness.click("open-their-pull-request", cx);
    let address = cx.opened_url();
    assert_eq!(
        address.as_deref(),
        Some("https://github.com/acme/sync-service/pull/88")
    );
}

#[gpui::test]
fn new_commits_show_only_when_you_ask(cx: &mut TestAppContext) {
    let harness = open(&done(2), &[worktree()], cx);
    assert!(harness.is_on_screen(BAND, cx));
    assert_eq!(harness.calls_to(method::PULL_REQUEST_SHOW_NEW_COMMITS), 0);
    harness.click("show-new-commits", cx);
    let sent = harness.takod.sent(method::PULL_REQUEST_SHOW_NEW_COMMITS);
    assert_eq!(sent, [json!({"session": "api"})]);
    change(&harness, &done(0), cx);
    assert!(!harness.is_on_screen(BAND, cx));
}

#[gpui::test]
fn replaced_commits_show_only_when_you_ask(cx: &mut TestAppContext) {
    let harness = open(&done_with(0, true), &[worktree()], cx);
    assert!(harness.is_on_screen(BAND, cx));
    harness.click("show-new-commits", cx);
    assert_eq!(harness.calls_to(method::PULL_REQUEST_SHOW_NEW_COMMITS), 1);
    change(&harness, &done(0), cx);
    assert!(!harness.is_on_screen(BAND, cx));
}

#[gpui::test]
fn new_commits_tako_cant_get_keep_the_old_story(cx: &mut TestAppContext) {
    let harness = open(&done(2), &[worktree()], cx);
    let git_failed = |output: &str| {
        RpcError::git_failed(GitFailedData {
            command: None,
            repo: None,
            exit: None,
            output: output.to_string(),
        })
    };
    let failed = git_failed("fatal: bad object");
    harness
        .takod
        .fail_with(method::PULL_REQUEST_SHOW_NEW_COMMITS, failed);
    harness.click("show-new-commits", cx);
    assert!(harness.is_on_screen("no-news", cx));
    assert!(!harness.is_on_screen(BAND, cx));
    assert!(harness.is_on_screen("file-/tako/sessions/api/pull-request/a.ts", cx));

    let no_agent = git_failed("no agent");
    harness.takod.fail_with(method::ERROR_ASK, no_agent);
    harness.click("ask-about-the-news", cx);
    let shown = &harness.takod.sent(method::ERROR_ASK)[0]["shown"];
    assert_eq!(shown["message"], "tako can't get the 2 new commits");
    assert_eq!(shown["output"], "fatal: bad object");
    assert!(harness.is_on_screen("news-ask-error", cx));

    change(&harness, &done(3), cx);
    assert!(harness.is_on_screen(BAND, cx));
    change(&harness, &done(2), cx);

    harness.click("try-the-news-again", cx);
    assert_eq!(harness.calls_to(method::PULL_REQUEST_SHOW_NEW_COMMITS), 2);
    change(&harness, &done(0), cx);
    assert!(!harness.is_on_screen("no-news", cx));
}

#[gpui::test]
fn a_fetch_that_fails_says_so_and_keeps_the_old_story(cx: &mut TestAppContext) {
    let why = "git@github.com: Permission denied (publickey).";
    let failed_with = |new_commits: u32| {
        let mut reading = done(new_commits);
        reading["pull_request"]["fetch_failed"] = json!(why);
        reading
    };
    let harness = open(&failed_with(0), &[worktree()], cx);
    assert!(harness.is_on_screen("no-news", cx));
    assert!(harness.is_on_screen("file-/tako/sessions/api/pull-request/a.ts", cx));

    harness.click("ask-about-the-news", cx);
    let shown = &harness.takod.sent(method::ERROR_ASK)[0]["shown"];
    assert_eq!(shown["message"], "tako can't get its new commits");
    assert_eq!(shown["output"], why);

    harness.click("try-the-news-again", cx);
    let sent = harness.takod.sent(method::PULL_REQUEST_READ_AGAIN);
    assert_eq!(sent, [json!({"session": "api", "folder": null})]);
    assert_eq!(harness.calls_to(method::PULL_REQUEST_SHOW_NEW_COMMITS), 0);

    change(&harness, &failed_with(1), cx);
    assert!(harness.is_on_screen(BAND, cx));
    assert!(!harness.is_on_screen("no-news", cx));
    change(&harness, &done(0), cx);
    assert!(!harness.is_on_screen("no-news", cx));
}

#[gpui::test]
fn you_choose_the_folder_of_a_repo_tako_cant_find(cx: &mut TestAppContext) {
    let harness = stopped(&json!({"kind": "needs_a_folder"}), cx);
    assert_shows(&harness, "needs-its-folder", cx);
    harness.click("choose-its-folder", cx);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        None
    });
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::PULL_REQUEST_READ_AGAIN), 0);

    harness.click("choose-its-folder", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from(API_FOLDER)]));
    cx.run_until_parked();
    let sent = harness.takod.sent(method::PULL_REQUEST_READ_AGAIN);
    assert_eq!(sent, [json!({"session": "api", "folder": API_FOLDER})]);
}

#[gpui::test]
fn a_folder_that_is_gone_says_so(cx: &mut TestAppContext) {
    let harness = stopped(&json!({"kind": "needs_a_folder"}), cx);
    let gone = RpcError::bad_folder(Path::new(API_FOLDER));
    harness
        .takod
        .fail_with(method::PULL_REQUEST_READ_AGAIN, gone);
    harness.click("choose-its-folder", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from(API_FOLDER)]));
    cx.run_until_parked();
    assert_shows(&harness, "needs-its-folder", cx);
    assert!(harness.is_on_screen("pull-request-call-error", cx));
}

#[gpui::test]
fn a_signed_out_cli_shows_its_command_and_try_again(cx: &mut TestAppContext) {
    let problem =
        json!({"reason": "signed_out", "host": "github.com", "host_type": "github", "remotes": []});
    let harness = stopped(&json!({"kind": "not_ready", "problem": problem}), cx);
    assert_shows(&harness, "cli-signed-out", cx);
    harness.click("copy-the-command", cx);
    let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
    assert_eq!(copied.as_deref(), Some("gh auth login"));
    harness.click(TRY_AGAIN, cx);
    let sent = harness.takod.sent(method::PULL_REQUEST_READ_AGAIN);
    assert_eq!(sent, [json!({"session": "api", "folder": null})]);
}

#[gpui::test]
fn a_missing_cli_cant_open_the_pull_request(cx: &mut TestAppContext) {
    let problem = json!({"reason": "cli_missing", "host": "github.com", "host_type": "github", "remotes": []});
    let harness = stopped(&json!({"kind": "not_ready", "problem": problem}), cx);
    assert_shows(&harness, "cant-open-the-pull-request", cx);
}

#[gpui::test]
fn a_pull_request_it_cant_find_offers_three_buttons(cx: &mut TestAppContext) {
    let harness = stopped(&json!({"kind": "not_found"}), cx);
    assert_shows(&harness, "cant-open-the-pull-request", cx);
    harness.click("open-on-its-host", cx);
    assert!(cx.opened_url().is_some());
    harness.click("ask-about-it", cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(
        sent[0]["source"],
        json!({"kind": "pull_request", "session": "api"})
    );
    let shown = &sent[0]["shown"];
    assert_eq!(shown["message"], "tako can't open pull request #88");
    harness.click(TRY_AGAIN, cx);
    assert_eq!(harness.calls_to(method::PULL_REQUEST_READ_AGAIN), 1);
}

#[gpui::test]
fn an_agent_that_cant_start_says_so_under_the_buttons(cx: &mut TestAppContext) {
    let harness = stopped(&json!({"kind": "failed", "output": "fatal: no route"}), cx);
    let failed = RpcError::git_failed(GitFailedData {
        command: None,
        repo: None,
        exit: None,
        output: "no agent".to_string(),
    });
    harness.takod.fail_with(method::ERROR_ASK, failed);
    harness.click("ask-about-it", cx);
    let sent = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(sent[0]["shown"]["output"], "fatal: no route");
    assert!(harness.is_on_screen("pull-request-call-error", cx));
}
