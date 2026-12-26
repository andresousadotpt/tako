use tako_protocol::types::{GivenTitle, TitleFrom};
use tako_protocol::worktree::GitFailedData;

use super::diff_story::{at_rest, entry, sync_files, tell, web_files};
use super::right_pane::*;
use super::*;

const MOCKUP: &str = "213-pull-request-story";
const LINK: &str = "https://github.com/acme/sync-service/pull/88";
const TITLE: &str = "Sync writes now retry with backoff";
const CLIENT: &str = "src/sync/client.ts";

fn title() -> SessionTitle {
    SessionTitle {
        given: Some(GivenTitle {
            text: TITLE.to_string(),
            from: TitleFrom::PullRequest,
        }),
        ..SessionTitle::default()
    }
}

fn reading(reading: Value) -> Arc<FakeTakod> {
    let sync = sample_worktree(SYNC, "reader", &sync_files());
    let web = sample_worktree(WEB, "reader", &web_files());
    let takod = at_rest(&[sync, web]);
    let mut session = sample_summary(SAMPLE_SESSION, &[SYNC], SessionState::Done);
    session.title = title();
    takod.set_sessions(vec![session]);
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "title": title(),
            "folders": [sample_folder(SYNC)],
            "repos": [{
                "repo": "github.com/acme/sync-service",
                "folder": sample_folder(SYNC),
            }],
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
        }),
    );
    takod
}

fn stopped(kind: Value) -> Arc<FakeTakod> {
    let takod = reading(kind);
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": []}));
    takod
}

fn done(ended: Value, new_commits: u32) -> Arc<FakeTakod> {
    done_with(ended, "new_commits", json!(new_commits))
}

fn done_with(ended: Value, news: &str, value: Value) -> Arc<FakeTakod> {
    let mut pull_request = json!({
        "worktree": sample_worktree_folder(SYNC),
        "title": TITLE,
        "author": "maya",
        "base": "main",
        "branch": "fix/retry",
        "ended": ended,
        "new_commits": 0,
    });
    pull_request[news] = value;
    let takod = reading(json!({"kind": "done", "pull_request": pull_request}));
    let mut worktree = sample_worktree(SYNC, "reader", &sync_files());
    worktree["watching"] = json!("pull_request");
    worktree["arms"] = json!([]);
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": [worktree]}));
    let why = json!({"text": TITLE, "repo": null, "from": "title"});
    let side_effects = ["src/sync/client.test.ts", "src/sync/index.ts"];
    let side_effects = side_effects.map(|path| entry(SYNC, None, &[path]));
    let main = vec![entry(SYNC, None, &[CLIENT])];
    tell(takod, vec![why], main, side_effects.to_vec())
}

fn ended_yesterday(how: &str) -> Value {
    let yesterday = jiff::ZonedDateTime::now()
        .yesterday()
        .expect("there's a yesterday");
    json!({"how": how, "at": yesterday.timestamp().to_string()})
}

fn open() -> Arc<FakeTakod> {
    done(Value::Null, 0)
}

fn new_commits() -> Arc<FakeTakod> {
    done(Value::Null, 2)
}

fn cant_get_new_commits() -> Arc<FakeTakod> {
    that_cant_show_them(new_commits())
}

fn cant_get_the_new_version() -> Arc<FakeTakod> {
    that_cant_show_them(commits_replaced())
}

fn cant_fetch_new_commits() -> Arc<FakeTakod> {
    let why = json!("git@github.com: Permission denied (publickey).");
    done_with(Value::Null, "fetch_failed", why)
}

fn that_cant_show_them(takod: Arc<FakeTakod>) -> Arc<FakeTakod> {
    let failed = GitFailedData {
        command: None,
        repo: None,
        exit: Some(128),
        output: "fatal: unable to read tree 8f3c1a2e".to_string(),
    };
    let failed = RpcError::git_failed(failed);
    takod.fail_with(method::PULL_REQUEST_SHOW_NEW_COMMITS, failed);
    takod
}

fn commits_replaced() -> Arc<FakeTakod> {
    done_with(Value::Null, "commits_replaced", json!(true))
}

fn merged() -> Arc<FakeTakod> {
    done(ended_yesterday("merged"), 0)
}

fn closed() -> Arc<FakeTakod> {
    done(ended_yesterday("closed"), 0)
}

fn loading() -> Arc<FakeTakod> {
    stopped(json!({"kind": "loading"}))
}

fn needs_a_folder() -> Arc<FakeTakod> {
    stopped(json!({"kind": "needs_a_folder"}))
}

fn signed_out() -> Arc<FakeTakod> {
    let problem =
        json!({"reason": "signed_out", "host": "github.com", "host_type": "github", "remotes": []});
    stopped(json!({"kind": "not_ready", "problem": problem}))
}

fn not_found() -> Arc<FakeTakod> {
    stopped(json!({"kind": "not_found"}))
}

fn failed() -> Arc<FakeTakod> {
    let output = "fatal: unable to access 'https://github.com/acme/sync-service.git/': Could not resolve host: github.com";
    stopped(json!({"kind": "failed", "output": output}))
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn pull_request_story_screens() {
    preview_pane("213-open", MOCKUP, open, DIFF);
    preview_pane("213-new-commits", MOCKUP, new_commits, DIFF);
    preview_pane("213-commits-replaced", MOCKUP, commits_replaced, DIFF);
    let asked = Look {
        shows_new_commits: true,
        ..DIFF
    };
    preview_pane(
        "213-cant-get-new-commits",
        MOCKUP,
        cant_get_new_commits,
        asked,
    );
    preview_pane(
        "213-cant-get-the-new-version",
        MOCKUP,
        cant_get_the_new_version,
        asked,
    );
    preview_pane(
        "213-cant-fetch-new-commits",
        MOCKUP,
        cant_fetch_new_commits,
        DIFF,
    );
    preview_pane("213-merged", MOCKUP, merged, DIFF);
    preview_pane("213-closed", MOCKUP, closed, DIFF);
    preview_pane("213-loading", MOCKUP, loading, DIFF);
    preview_pane("213-needs-a-folder", MOCKUP, needs_a_folder, DIFF);
    preview_pane("213-signed-out", MOCKUP, signed_out, DIFF);
    preview_pane("213-not-found", MOCKUP, not_found, DIFF);
    preview_pane("213-failed", MOCKUP, failed, DIFF);
    let narrow = Look {
        window: NARROW,
        ..DIFF
    };
    preview_pane("213-new-commits-narrow", MOCKUP, new_commits, narrow);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn pull_request_link_in_the_palette_screen() {
    let screen = Screen {
        palette: Some(LINK),
        ..Screen::session()
    };
    preview_screen(
        "213-palette",
        &format!("ship-a-feature/{MOCKUP}.png"),
        screen,
    );
}
