use super::*;
use crate::previews::right_pane::{patch, sample_changed_file};

const PAGE: &str = "delegate-to-a-bot/277-bots-edit-and-changes.png";
const TALL: (f32, f32) = (1440., 1560.);
const GOAL: &str = "Watch my open PRs until each one is merged.\n\n- Fix a failed check. Ask me before you change a test.";
const BRANCH: &str = "tako/pr-watcher/retry-uploads";
const QUEUE: &str = "src/upload/queue.ts";
const TEST: &str = "src/upload/queue.test.ts";
const SCRIPTS: &str = "package.json";
const QUEUE_CHANGE: &str = r"@@ -41,3 +41,4 @@
 export async function flush(queue: Queue) {
-  setTimeout(() => queue.drain(), 50)
+  await queue.settled()
+  return queue.drain()
 }
";

fn set_up(changes: Value) -> Value {
    let fields = json!({
        "goal": GOAL,
        "permissions": {"allow": ["run(npm test *)"], "ask": [], "deny": ["run(git push *)"]},
    });
    with_fields(with_fields(waits(), fields), changes)
}

fn settings(name: &'static str, bot: Value, does: &'static [&'static str]) -> Look {
    Look {
        mockup: PAGE,
        size: TALL,
        does,
        ..look(name, one(bot))
    }
}

fn run_id() -> Value {
    chat::session()["session"].clone()
}

fn worktree(files: &Value, watching: &str) -> Value {
    json!({
        "worktree": sample_folder("sync-service"), "session": run_id(), "repo": SYNC,
        "arms": ["pr-watcher-1"], "branch": BRANCH, "base": "a", "head": "b", "files": files,
        "more_files": 0, "revision": 1, "watching": watching,
        "read_at": "2026-12-18T09:14:00Z",
    })
}

fn after_its_run() -> Value {
    let mut session = chat::session();
    session["arms"][0]["state"] = json!("stopped");
    session["arms"][0]["in_turn"] = json!(false);
    session
}

fn three_files(takod: &FakeTakod) {
    takod.set_reply(method::SESSION_GET, after_its_run());
    let files = json!([
        sample_changed_file(QUEUE, 2, 1),
        sample_changed_file(TEST, 6, 2),
        sample_changed_file(SCRIPTS, 1, 0),
    ]);
    takod.set_reply(
        method::WORKTREE_WATCH,
        json!({"worktrees": [worktree(&files, "events")]}),
    );
    takod.set_diff(&sample_folder("sync-service"), QUEUE, patch(QUEUE_CHANGE));
    let entry = |what: Option<&str>, path: &str| {
        json!({
            "repo": SYNC, "worktree": sample_folder("sync-service"), "what": what,
            "paths": [path],
        })
    };
    let why = json!({
        "text": "Watch my open PRs until each one is merged.", "repo": null, "from": "prompt",
    });
    takod.set_reply(
        method::STORY_GET,
        json!({
            "why": [why], "main": [entry(None, QUEUE)], "revision": 1,
            "side_effects": [
                entry(Some("1 changed test"), TEST),
                entry(Some("package.json: 1 new script"), SCRIPTS),
            ],
        }),
    );
}

fn a_gone_worktree(takod: &FakeTakod) {
    takod.set_reply(
        method::WORKTREE_WATCH,
        json!({"worktrees": [worktree(&json!([]), "gone")]}),
    );
}

fn changes(name: &'static str, changed: fn(&FakeTakod)) -> Look {
    let work = json!({"work": {
        "folder": sample_folder("sync-service"), "branch": BRANCH, "commit": null,
        "changes": {"commits": 1, "files": 3}, "pull_request": null, "pull_request_ended": null,
    }});
    let report = ended(
        "2026-12-18T09:02:00Z",
        "2026-12-18T09:14:00Z",
        "Fixed the flaky upload test.",
    );
    Look {
        mockup: PAGE,
        thread: Some(chat::thread()),
        changed: Some(changed),
        does: &["show the changes"],
        ..look(name, one(watcher(with(report, work))))
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_edit() {
    let goal = &["show the settings", "edit the goal"];
    preview(&settings("277-bots-edit-goal", set_up(json!({})), goal));
    let rule = &["show the settings", "write the rule edit(src/**)"];
    preview(&settings("277-bots-new-rule", set_up(json!({})), rule));
    let wrong = &["show the settings", "write the rule run npm test"];
    preview(&settings("277-bots-wrong-rule", set_up(json!({})), wrong));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_what_starts_it() {
    let weekly = json!({"trigger": {
        "by": "cron", "cron": "0 9 * * 1", "when": "Mondays at 09:00", "next": null,
    }});
    let change = &["show the settings", "change what starts it"];
    preview(&settings("277-bots-set-times", set_up(weekly), change));
    let github = &["show the settings", "start it from GitHub"];
    preview(&settings("277-bots-github", set_up(json!({})), github));
    let full_access = set_up(json!({"mode": "full_access"}));
    preview(&settings("277-bots-ruled-out", full_access, github));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_changes() {
    preview(&changes("277-bots-changes", three_files));
    preview(&changes("277-bots-changes-gone", a_gone_worktree));
}
