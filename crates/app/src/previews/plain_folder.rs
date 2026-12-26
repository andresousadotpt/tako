use std::env;

use tako_protocol::arm::WRITES_IN_YOUR_FOLDER;
use tako_protocol::session::WhyOnlyReads;

use super::right_pane::{SYNC, patch, sample_changed_file, sample_worktree, set_counted_diffs};
use super::*;

mod repo;
mod undo;

const FOLDER_ID: &str = "folder/9f2c1e0";
const LIFETIMES: &str = "src/lifetimes.rs";
const LIFETIMES_CHANGE: &str = "@@ -3,3 +3,3 @@
 fn longest(a: &str, b: &str) {
-    todo!()
+    if a.len() > b.len() { a } else { b }
 }
";
const MOCKUP: &str = "ship-a-feature/210-arm-in-your-folder.png";

fn arm_in(folder: &Path, name: &str, mode: &str) -> Value {
    let mut arm = sample_arm(name, "claude-code", true);
    arm["repo"] = json!(FOLDER_ID);
    arm["worktree"] = json!(null);
    arm["branch"] = json!(null);
    arm["your_folder"] = json!(folder);
    arm["mode"]["mode"] = json!(mode);
    arm
}

fn takod_in(folder: &Path, mode: &str, only_reads: Value, arms: &[Value]) -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [folder],
            "repos": [{"repo": FOLDER_ID, "folder": folder}],
            "mode": mode,
            "only_reads": only_reads,
            "model": null,
            "arms": arms,
        }),
    );
    takod.set_reply(method::REPO_BRANCH, json!({"branch": null}));
    takod.set_reply(
        method::REPO_LIST,
        json!({"repos": [{"repo": FOLDER_ID, "folders": [folder]}], "last_used": {}}),
    );
    takod.set_sessions(vec![SessionSummary {
        folders: vec![folder.to_path_buf()],
        ..sample_summary(SAMPLE_SESSION, &[], SessionState::Running)
    }]);
    takod
}

fn your_prompt() -> Value {
    json!({
        "sessionUpdate": "user_message_chunk",
        "content": {"type": "text", "text": "Add an exercise about lifetimes."},
    })
}

fn one_arm_writes() -> Arc<FakeTakod> {
    let course = sample_folder("course");
    let mut waiting = arm_in(&course, "writer-2", "ask");
    waiting["waits_for"] = json!("writer-1");
    let arms = [
        arm_in(&course, "writer-1", "ask"),
        waiting,
        arm_in(&course, "reader-1", "read_only"),
    ];
    let takod = takod_in(&course, "ask", json!(null), &arms);
    let line = json!({
        "sessionUpdate": WRITES_IN_YOUR_FOLDER,
        "arm": "writer-1",
        "folder": course,
    });
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": [your_prompt(), line], "lost": false}),
    );
    takod
}

fn arms_only_read() -> Arc<FakeTakod> {
    let documents = env::home_dir().unwrap_or_default().join("Documents");
    let only_reads = json!({"folder": documents, "why": WhyOnlyReads::BigFolder});
    let arms = [arm_in(&documents, "reader-1", "read_only")];
    let takod = takod_in(&documents, "read_only", only_reads, &arms);
    takod.set_reply(
        method::ARM_HISTORY,
        json!({"updates": [your_prompt()], "lost": false}),
    );
    takod
}

fn at_two_past_two() -> String {
    let today = jiff::ZonedDateTime::now().date().at(14, 2, 0, 0);
    let at = today.to_zoned_datetime(jiff::tz::TimeZone::system());
    at.expect("today has a 14:02").timestamp().to_string()
}

fn changed_course(files: &Value, left_out: &Value) -> Value {
    json!({
        "worktree": sample_folder("course"),
        "session": SAMPLE_SESSION,
        "repo": FOLDER_ID,
        "arms": ["writer-1"],
        "branch": null,
        "since": {"arm": "writer-1", "at": at_two_past_two(), "started_again": false},
        "base": "a",
        "head": "a",
        "files": files,
        "more_files": 0,
        "left_out": left_out,
        "revision": 1,
        "watching": "events",
        "read_at": "2026-12-25T14:04:00Z",
    })
}

fn course_with(shown: &[Value]) -> Arc<FakeTakod> {
    let course = sample_folder("course");
    let mut arm = arm_in(&course, "writer-1", "ask");
    arm["in_turn"] = json!(false);
    let takod = takod_in(&course, "ask", json!(null), &[arm]);
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": shown}));
    takod.set_diff(&course, LIFETIMES, patch(LIFETIMES_CHANGE));
    takod
}

fn one_changed_file() -> Value {
    json!([sample_changed_file(LIFETIMES, 1, 1)])
}

fn two_left_out() -> Value {
    json!([
        {"path": ".env", "why": "often_holds_secrets"},
        {"path": "data/words.bin", "why": "too_large", "bytes": 12 * 1024 * 1024},
    ])
}

fn since_the_arm_started() -> Arc<FakeTakod> {
    course_with(&[changed_course(&one_changed_file(), &json!([]))])
}

fn files_tako_doesnt_copy() -> Arc<FakeTakod> {
    course_with(&[changed_course(&one_changed_file(), &two_left_out())])
}

fn as_it_was() -> Arc<FakeTakod> {
    course_with(&[changed_course(&json!([]), &json!([]))])
}

fn next_to_a_repo() -> Arc<FakeTakod> {
    let files = json!([sample_changed_file("src/sync/client.ts", 2, 1)]);
    let takod = course_with(&[
        changed_course(&one_changed_file(), &two_left_out()),
        sample_worktree(SYNC, "writer-1", &files),
    ]);
    set_counted_diffs(&takod, SYNC, &files);
    takod
}

fn copies_that_broke() -> Arc<FakeTakod> {
    let mut course = changed_course(&one_changed_file(), &json!([]));
    course["since"]["started_again"] = json!(true);
    course_with(&[course])
}

fn gone() -> Arc<FakeTakod> {
    let mut course = changed_course(&json!([]), &json!([]));
    course["watching"] = json!("gone");
    course_with(&[course])
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn plain_folder_diff_tab() {
    let screen = |takod: fn() -> Arc<FakeTakod>| Screen {
        takod,
        ..Screen::session()
    };
    let screens = [
        ("210-since-the-arm-started", screen(since_the_arm_started)),
        ("210-files-tako-doesnt-copy", screen(files_tako_doesnt_copy)),
        ("210-as-it-was", screen(as_it_was)),
        ("210-next-to-a-repo", screen(next_to_a_repo)),
        ("210-copies-that-broke", screen(copies_that_broke)),
        ("210-the-folder-is-gone", screen(gone)),
    ];
    for (name, screen) in screens {
        preview_screen(name, MOCKUP, screen);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn plain_folder_screens() {
    let one_arm_writes = Screen {
        takod: one_arm_writes,
        ..Screen::session()
    };
    preview_screen("210-one-arm-writes", MOCKUP, one_arm_writes);
    let arms_only_read = Screen {
        takod: arms_only_read,
        ..Screen::session()
    };
    preview_screen("210-arms-only-read", MOCKUP, arms_only_read);
}
