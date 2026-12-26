mod save_as;

use super::*;

const SCRATCH: &str = "/w/.tako/scratch/api";
const SCRATCH_ID: &str = "folder/9f2c1e0";
const BAR: &str = "in-the-scratch-folder";
const NEW_FILE: &str = "file-row-/w/.tako/scratch/api/btree.rs";

fn scratch(files: &Value) -> Value {
    let mut folder = worktree(SCRATCH, "writer", &[]);
    folder["repo"] = json!(SCRATCH_ID);
    folder["branch"] = json!(null);
    folder["files"] = files.clone();
    folder["since"] = json!({
        "arm": "writer",
        "at": "2026-12-25T14:02:00Z",
        "started_again": false,
    });
    folder
}

fn one_file(status: &str, removed: u32) -> Value {
    json!([{
        "path": "btree.rs",
        "old_path": null,
        "status": status,
        "added": 38,
        "removed": removed,
        "uncommitted": true,
        "revision": 1,
    }])
}

fn open_with(shown: &Value, folders: &[&str], cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(std::slice::from_ref(shown));
    let mut info = api_session(vec![listed_arm("writer", "claude-code", false)]);
    info["folders"] = json!(folders);
    info["scratch"] = json!(SCRATCH);
    info["repos"] = json!([{"repo": SCRATCH_ID, "folder": SCRATCH}]);
    takod.set_reply(method::SESSION_GET, info);
    takod.set_diff(Path::new(SCRATCH), "btree.rs", diff(2, 1));
    open(takod, cx)
}

#[gpui::test]
fn before_the_first_change_the_diff_tab_offers_a_terminal(cx: &mut TestAppContext) {
    let harness = open_with(&scratch(&json!([])), &[SCRATCH], cx);
    assert!(harness.is_on_screen("no-changes", cx));
    assert!(harness.is_on_screen("new-terminal-from-diff", cx));
    assert!(!harness.is_on_screen("no-changes-in-your-folder", cx));

    harness.click("files-tab", cx);
    assert!(harness.is_on_screen(BAR, cx));
    assert!(harness.is_on_screen("no-changed-files", cx));
}

#[gpui::test]
fn after_undo_the_scratch_folder_is_as_it_was(cx: &mut TestAppContext) {
    let mut undone = scratch(&json!([]));
    undone["can_redo"] = json!(true);
    let harness = open_with(&undone, &[SCRATCH], cx);
    assert!(harness.is_on_screen("no-changes-in-your-folder", cx));
}

#[gpui::test]
fn the_files_tab_shows_new_files_with_their_lines(cx: &mut TestAppContext) {
    let harness = open_with(&scratch(&one_file("added", 0)), &[SCRATCH], cx);
    assert_eq!(shown_counts(&harness, cx), "+38");
    harness.click("files-tab", cx);
    for part in [BAR, NEW_FILE, "new-file-new · 38 lines"] {
        assert!(harness.is_on_screen(part, cx), "{part}");
    }
    harness.click(NEW_FILE, cx);
    assert!(!harness.is_on_screen(BAR, cx));
}

#[gpui::test]
fn a_changed_file_shows_both_counts(cx: &mut TestAppContext) {
    let harness = open_with(&scratch(&one_file("modified", 2)), &[SCRATCH], cx);
    assert_eq!(shown_counts(&harness, cx), "+38 −2");
    harness.click("files-tab", cx);
    assert!(harness.is_on_screen(NEW_FILE, cx));
    assert!(!harness.is_on_screen("new-file-new · 38 lines", cx));
}

#[gpui::test]
fn with_a_folder_of_yours_the_files_tab_is_the_usual_one(cx: &mut TestAppContext) {
    let shown = scratch(&one_file("added", 0));
    let harness = open_with(&shown, &[SCRATCH, API_FOLDER], cx);
    assert_eq!(shown_counts(&harness, cx), "+38 −0");
    harness.click("files-tab", cx);
    assert!(!harness.is_on_screen(BAR, cx));
    assert!(harness.is_on_screen(NEW_FILE, cx));
}
