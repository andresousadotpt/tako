use std::fs;
use std::path::Path;
use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::diff::{FileDiff, NoText};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::Harness;
use super::bots_page::{last, open, watcher, with_bots};
use super::buttons::press;
use crate::bots_page::samples::{run, with};

const TODAY: &str = "2026-12-18T09:02:00Z";
const RUN: &str = "run-2026-12-18T09:02:00Z";
const QUEUE: &str = "src/upload/queue.ts";
const FOLDER: &str = "/w/sync-service";

fn done(files: usize) -> Value {
    with(
        run("done", TODAY),
        json!({
            "ended": "2026-12-18T09:14:00Z", "report": "Fixed the flaky test.",
            "work": {
                "folder": FOLDER, "branch": "tako/pr-watcher/retry-uploads", "commit": null,
                "changes": {"commits": 1, "files": files}, "pull_request": null,
                "pull_request_ended": null,
            },
        }),
    )
}

fn worktree(folder: &Path, files: &[&str], watching: &str) -> Value {
    let files = files.iter().map(|path| {
        json!({
            "path": path, "old_path": null, "status": "modified", "added": 2, "removed": 1,
            "uncommitted": false, "revision": 1,
        })
    });
    json!({
        "worktree": folder, "session": RUN, "repo": "github.com/acme/sync-service",
        "arms": ["watcher"], "branch": "tako/pr-watcher/retry-uploads", "base": "a", "head": "b",
        "files": files.collect::<Vec<_>>(), "more_files": 0, "revision": 1,
        "watching": watching, "read_at": "2026-12-18T09:14:00Z",
    })
}

fn session(folder: &Path) -> Value {
    json!({
        "session": RUN, "folders": [folder],
        "repos": [{"repo": "github.com/acme/sync-service", "folder": folder}],
        "mode": "ask", "model": null,
        "arms": [{
            "arm": "watcher", "agent": "claude-code", "repo": "github.com/acme/sync-service",
            "worktree": folder, "branch": "tako/pr-watcher/retry-uploads", "state": "stopped",
            "mode": null, "model": null, "paused": null, "in_turn": false,
        }],
    })
}

fn takod_with(newest: &Value, worktree: Value) -> Arc<FakeTakod> {
    let takod = with_bots(vec![with(watcher(), json!({"newest": newest}))]);
    takod.set_reply(method::BOT_RUNS, json!({"runs": [newest]}));
    takod.set_reply(method::SESSION_GET, session(Path::new(FOLDER)));
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": [worktree]}));
    takod
}

fn ready() -> Arc<FakeTakod> {
    takod_with(&done(1), worktree(Path::new(FOLDER), &[QUEUE], "events"))
}

fn watched(harness: &Harness) -> Value {
    last(harness, method::WORKTREE_WATCH)["session"].clone()
}

#[gpui::test]
fn the_changes_take_the_place_of_the_chat(cx: &mut TestAppContext) {
    let harness = open(ready(), cx);
    harness.click("show-the-changes", cx);
    assert!(harness.is_on_screen("bot-changes", cx));
    assert!(harness.is_on_screen("file-/w/sync-service/src/upload/queue.ts", cx));
    assert!(!harness.is_on_screen("composer", cx));
    assert!(!harness.is_on_screen("bot-chat", cx));
    assert_eq!(watched(&harness), RUN);
    harness.click("back-to-the-report", cx);
    assert!(harness.is_on_screen("bot-report", cx));
    assert!(harness.is_on_screen("composer", cx));
    assert_eq!(watched(&harness), Value::Null);
}

#[gpui::test]
fn the_runs_tab_shows_the_changes_of_a_run(cx: &mut TestAppContext) {
    let harness = open(ready(), cx);
    harness.click("tab-runs", cx);
    harness.click("show-the-changes", cx);
    assert!(harness.is_on_screen("bot-changes", cx));
    harness.click("back-to-the-report", cx);
    assert!(harness.is_on_screen("open-run", cx));
    harness.click("show-the-changes", cx);
    harness.click("tab-runs", cx);
    assert!(!harness.is_on_screen("bot-changes", cx));
}

#[gpui::test]
fn a_run_with_no_changes_has_no_button(cx: &mut TestAppContext) {
    let worktree = worktree(Path::new(FOLDER), &[], "events");
    let harness = open(takod_with(&done(0), worktree), cx);
    assert!(harness.is_on_screen("bot-report", cx));
    assert!(!harness.is_on_screen("show-the-changes", cx));
}

#[gpui::test]
fn a_deleted_worktree_says_that_its_changes_are_gone(cx: &mut TestAppContext) {
    let gone = worktree(Path::new(FOLDER), &[], "gone");
    let harness = open(takod_with(&done(1), gone), cx);
    harness.click("show-the-changes", cx);
    assert!(harness.is_on_screen("bot-changes-are-gone", cx));
    harness.click("back-to-the-report", cx);
    assert!(harness.is_on_screen("bot-report", cx));
}

#[gpui::test]
fn changes_that_takod_cant_list_say_why(cx: &mut TestAppContext) {
    let takod = ready();
    takod.fail_with(
        method::WORKTREE_WATCH,
        RpcError::internal("The disk is full."),
    );
    let harness = open(takod, cx);
    harness.click("show-the-changes", cx);
    assert!(harness.is_on_screen("changes-failed", cx));
    harness.click("changes-ask-an-agent", cx);
    let asked = last(&harness, method::ERROR_ASK);
    assert_eq!(asked["source"]["kind"], "changes");
    assert_eq!(asked["source"]["session"], RUN);
}

#[gpui::test]
fn a_session_you_open_next_keeps_its_own_changes(cx: &mut TestAppContext) {
    let takod = ready();
    takod.set_sessions(vec![super::session("api", "/Users/example/repos/api")]);
    let harness = open(takod, cx);
    harness.click("show-the-changes", cx);
    harness.click("session-api", cx);
    assert_eq!(watched(&harness), "api");
    harness.click("page-bots", cx);
    assert!(!harness.is_on_screen("bot-changes", cx));
    assert_eq!(watched(&harness), Value::Null);
}

#[gpui::test]
fn a_file_opens_in_the_editor_and_closing_it_goes_back(cx: &mut TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().canonicalize().unwrap();
    fs::create_dir_all(folder.join("src/upload")).unwrap();
    fs::write(folder.join(QUEUE), "one\n").unwrap();
    let takod = takod_with(&done(1), worktree(&folder, &[QUEUE], "events"));
    takod.set_reply(method::SESSION_GET, session(&folder));
    takod.set_diff(
        &folder,
        QUEUE,
        FileDiff {
            no_text: Some(NoText::TooBig),
            revision: 1,
            ..FileDiff::default()
        },
    );
    let harness = open(takod, cx);
    harness.click("show-the-changes", cx);
    let link = format!("open-in-the-editor-{}", folder.join(QUEUE).display());
    harness.click(link.leak(), cx);
    assert!(harness.is_on_screen("editor", cx));
    assert!(!harness.is_on_screen("composer", cx));
    press(&harness, "cmd-w", cx);
    assert!(!harness.is_on_screen("editor", cx));
    assert!(harness.is_on_screen("bot-changes", cx));
    assert_eq!(watched(&harness), RUN);
}
