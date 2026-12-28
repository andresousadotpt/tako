use std::env;

use gpui::{Modifiers, MouseMoveEvent, PlatformInput, Point, ScrollDelta, ScrollEvent, point};
use tako_protocol::diff::{ChangedWords, FileDiff, NoLines, NoText};
use tako_protocol::storage::RepoId;
use tako_protocol::task::DiffSide;
use tako_protocol::worktree::GitFailedData;

use crate::side_pane::Tab;

use super::*;

const CLIENT: &str = "src/sync/client.ts";
const BANNER: &str = "src/components/SyncBanner.tsx";
pub(super) const SYNC: &str = "sync-service";
pub(super) const WEB: &str = "web";
const HEADING_AND_SIDE_EFFECT: f32 = 72.;
const LISTED_FILES: usize = 5_000;
const LINES_ABOVE_THE_CHANGE: usize = 37;
const LINES_BETWEEN_THE_CHANGES: usize = 20;
const LINES_ABOVE_THE_BANNER: usize = 11;
const FIRST_CHANGE: &str = r#" const BATCH_SIZE = 50
 
 export async function sync(batch: Change[]) {
-  const res = await push(batch)
+  const res = await withRetry(() => push(batch), {
+    tries: 3, backoff: "exponential",
+    key: batch.id,
+  })
   const data = await pull(res.cursor)
   return merge(data)
 }
 
+const isSafeToRepeat = (c: Change) => c.idempotent
 
 async function pull(cursor: Cursor) {
   const res = await get("/changes", cursor)
"#;
const SECOND_CHANGE: &str = r#"   return body.changes
 }
 
-const TIMEOUT_MS = 5_000
+const TIMEOUT_MS = 10_000
 
+function isTimeout(error: unknown) {
+  return error instanceof TimeoutError
+}
 
 async function push(batch: Change[]) {
   return post("/sync", batch, TIMEOUT_MS)
"#;
const WITH_A_BLANK: &str = r#"@@ -38,3 +38,11 @@
 const TIMEOUT_MS = 10_000
 
+async function push(batch: Change[]) {
+  return withRetry(() => send(batch), giveUp)
+}
+
+function giveUp(error: Error, tries: number) {
+  return false
+}
+
 async function pull(cursor: Cursor) {
"#;
const BANNER_CHANGE: &str = r#" export function SyncBanner({ state }: Props) {
-  return <Banner>{state}</Banner>
+  if (state === "retrying") {
+    return <Banner>Retrying…</Banner>
+  }
+  return <Banner>{state}</Banner>
 }
"#;

pub fn sample_worktree(repo: &str, arm: &str, files: &Value) -> Value {
    json!({
        "worktree": sample_worktree_folder(repo),
        "session": SAMPLE_SESSION,
        "repo": format!("github.com/acme/{repo}"),
        "arms": [arm],
        "branch": "tako/retry",
        "base": "a",
        "head": "b",
        "files": files,
        "more_files": 0,
        "revision": 1,
        "watching": "events",
        "read_at": "2026-12-21T12:04:00Z",
    })
}

pub fn sample_worktree_folder(repo: &str) -> PathBuf {
    env::home_dir()
        .unwrap_or_default()
        .join(".tako/worktrees/github.com/acme")
        .join(repo)
        .join("retry/writer-1")
}

pub fn sample_changed_file(path: &str, added: usize, removed: usize) -> Value {
    json!({
        "path": path,
        "old_path": null,
        "status": "modified",
        "added": added,
        "removed": removed,
        "uncommitted": true,
        "revision": 1,
    })
}

pub(super) fn with_worktrees(worktrees: &[Value]) -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": worktrees}));
    takod
}

pub(super) fn patch(text: &str) -> FileDiff {
    FileDiff {
        patch: text.to_string(),
        revision: 1,
        ..FileDiff::default()
    }
}

pub(super) fn set_counted_diffs(takod: &FakeTakod, repo: &str, files: &Value) {
    let folder = sample_worktree_folder(repo);
    for file in files.as_array().expect("the files are a list") {
        let path = file["path"].as_str().expect("a file has a path");
        let count = |name: &str| file[name].as_u64().unwrap_or_default() as usize;
        let diff = counted_diff(count("added"), count("removed"));
        takod.set_diff(&folder, path, diff);
    }
}

fn counted_diff(added: usize, removed: usize) -> FileDiff {
    let old = "-\n".repeat(removed);
    let new = "+\n".repeat(added);
    let first_old = removed.min(1);
    patch(&format!(
        "@@ -{first_old},{removed} +1,{added} @@\n{old}{new}"
    ))
}

fn client_diff() -> FileDiff {
    let above = " \n".repeat(LINES_ABOVE_THE_CHANGE);
    let between = " \n".repeat(LINES_BETWEEN_THE_CHANGES);
    let words = |side, line, start, end| ChangedWords {
        side,
        line,
        start,
        end,
    };
    FileDiff {
        words: vec![
            words(DiffSide::New, 41, 20, 36),
            words(DiffSide::New, 41, 47, 50),
            words(DiffSide::Old, 72, 19, 24),
            words(DiffSide::New, 76, 19, 25),
        ],
        ..patch(&format!(
            "@@ -1,76 +1,83 @@\n{above}{FIRST_CHANGE}{between}{SECOND_CHANGE}"
        ))
    }
}

pub(super) fn banner_diff() -> FileDiff {
    let above = " \n".repeat(LINES_ABOVE_THE_BANNER);
    patch(&format!("@@ -1,14 +1,17 @@\n{above}{BANNER_CHANGE}"))
}

pub fn compared() -> Arc<FakeTakod> {
    let takod = sample_takod();
    show_the_compared_files(&takod);
    takod
}

pub fn show_the_compared_files(takod: &FakeTakod) {
    let client = json!([sample_changed_file(CLIENT, 9, 2)]);
    let banner = json!([sample_changed_file(BANNER, 4, 1)]);
    let worktrees = [
        sample_worktree(SYNC, "tester", &client),
        sample_worktree(WEB, "writer", &banner),
    ];
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": worktrees}));
    takod.set_diff(&sample_worktree_folder(SYNC), CLIENT, client_diff());
    takod.set_diff(&sample_worktree_folder(WEB), BANNER, banner_diff());
}

pub fn show_the_blanks_file(takod: &FakeTakod) {
    let client = json!([sample_changed_file(CLIENT, 8, 0)]);
    let worktrees = [sample_worktree(SYNC, "writer-1", &client)];
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": worktrees}));
    takod.set_diff(&sample_worktree_folder(SYNC), CLIENT, patch(WITH_A_BLANK));
}

fn changed_words() -> Arc<FakeTakod> {
    let client = json!([sample_changed_file(CLIENT, 9, 2)]);
    let takod = with_worktrees(&[sample_worktree(SYNC, "tester", &client)]);
    takod.set_diff(&sample_worktree_folder(SYNC), CLIENT, client_diff());
    takod
}

fn seven_files() -> Arc<FakeTakod> {
    let sync = json!([
        sample_changed_file("src/sync/client.test.ts", 42, 0),
        sample_changed_file(CLIENT, 9, 2),
        sample_changed_file("src/sync/index.ts", 1, 1),
        sample_changed_file("src/sync/mock.ts", 6, 1),
    ]);
    let web = json!([
        sample_changed_file("src/components/SyncBanner.test.tsx", 0, 0),
        sample_changed_file(BANNER, 0, 0),
        sample_changed_file("src/i18n/en.json", 0, 0),
    ]);
    let takod = with_worktrees(&[
        sample_worktree(SYNC, "tester", &sync),
        sample_worktree(WEB, "writer", &web),
    ]);
    set_counted_diffs(&takod, SYNC, &sync);
    takod
}

fn files_with_no_lines() -> Arc<FakeTakod> {
    let mut renamed = sample_changed_file("src/sync/backoff.ts", 0, 0);
    renamed["old_path"] = json!("src/sync/wait.ts");
    let sync = json!([
        sample_changed_file("docs/retry.png", 0, 0),
        sample_changed_file("fixtures/batches.json", 12_480, 3),
        sample_changed_file("scripts/seed.sh", 0, 0),
        renamed,
        sample_changed_file(CLIENT, 9, 2),
        sample_changed_file("src/sync/queue.ts", 14, 3),
        sample_changed_file("vendor/proto", 0, 0),
    ]);
    let web = json!([sample_changed_file("public/demo.mp4", 0, 0)]);
    let takod = with_worktrees(&[
        sample_worktree(SYNC, "tester", &sync),
        sample_worktree(WEB, "tester", &web),
    ]);
    let no_text = |reason| FileDiff {
        no_text: Some(reason),
        ..patch("")
    };
    let folder = sample_worktree_folder(SYNC);
    takod.set_diff(&folder, "docs/retry.png", no_text(NoText::Binary));
    takod.set_diff(&folder, "fixtures/batches.json", no_text(NoText::TooBig));
    takod.set_diff(&folder, "vendor/proto", no_text(NoText::Submodule));
    takod.set_diff(
        &folder,
        "scripts/seed.sh",
        patch("old mode 100644\nnew mode 100755\n"),
    );
    takod.close_on_diff(&folder, CLIENT);
    let failed = GitFailedData {
        command: Some("git cat-file".to_string()),
        repo: None,
        exit: Some(128),
        output: "fatal: unable to read tree 8f3c1a2e".to_string(),
    };
    takod.fail_diff(&folder, "src/sync/queue.ts", RpcError::git_failed(failed));
    let web_folder = sample_worktree_folder(WEB);
    takod.set_diff(&web_folder, "public/demo.mp4", no_text(NoText::Filtered));
    takod
}

fn lines_tako_cant_show() -> Arc<FakeTakod> {
    let mut renamed = sample_changed_file("locales/pt.txt", 4, 2);
    renamed["old_path"] = json!("locales/pt-old.txt");
    let sync = json!([
        sample_changed_file("fixtures/batch.dat", 3, 1),
        sample_changed_file("locales/fr.txt", 1, 1),
        renamed,
    ]);
    let web = json!([
        sample_changed_file("scripts/build.bat", 48, 48),
        sample_changed_file("scripts/seed.sh", 12, 12),
    ]);
    let takod = with_worktrees(&[
        sample_worktree(SYNC, "tester", &sync),
        sample_worktree(WEB, "tester", &web),
    ]);
    let no_lines = |why, headers| FileDiff {
        no_lines: Some(why),
        ..patch(headers)
    };
    let binary = FileDiff {
        no_text: Some(NoText::Binary),
        ..patch("")
    };
    let folder = sample_worktree_folder(SYNC);
    takod.set_diff(&folder, "fixtures/batch.dat", binary);
    for path in ["locales/fr.txt", "locales/pt.txt"] {
        takod.set_diff(&folder, path, no_lines(NoLines::NotUtf8, ""));
    }
    let web_folder = sample_worktree_folder(WEB);
    for (path, headers) in [
        ("scripts/build.bat", ""),
        ("scripts/seed.sh", "old mode 100644\nnew mode 100755\n"),
    ] {
        takod.set_diff(&web_folder, path, no_lines(NoLines::LineEndings, headers));
    }
    takod
}

fn worktree_gone() -> Arc<FakeTakod> {
    let mut gone = sample_worktree(SYNC, "writer", &json!([]));
    gone["watching"] = json!("gone");
    let banner = json!([sample_changed_file(BANNER, 4, 1)]);
    let takod = with_worktrees(&[gone, sample_worktree(WEB, "tester", &banner)]);
    takod.set_diff(&sample_worktree_folder(WEB), BANNER, banner_diff());
    takod
}

fn too_many_files() -> Arc<FakeTakod> {
    let chunk = |file: usize| {
        let added = 1 + file * 2 % 5;
        sample_changed_file(&format!("dist/chunks/{file:04}.js"), added, 0)
    };
    let chunks: Value = (1..=LISTED_FILES).map(chunk).collect();
    let mut sync = sample_worktree(SYNC, "tester", &chunks);
    sync["more_files"] = json!(3_211);
    let web = json!([
        sample_changed_file("a.ts", 1, 0),
        sample_changed_file("b.ts", 1, 0),
        sample_changed_file("c.ts", 1, 0),
    ]);
    let takod = with_worktrees(&[sync, sample_worktree(WEB, "tester", &web)]);
    set_counted_diffs(&takod, SYNC, &chunks);
    set_counted_diffs(&takod, WEB, &web);
    takod
}

#[derive(Clone, Copy)]
pub(super) struct Look {
    pub(super) window: (f32, f32),
    pub(super) tab: Option<Tab>,
    pub(super) pointer: Option<Point<f32>>,
    pub(super) tries_again: bool,
    pub(super) shows_new_commits: bool,
    pub(super) opens: Option<(&'static str, &'static str)>,
    pub(super) cant_save: Option<&'static str>,
}

pub(super) const DIFF: Look = Look {
    window: (SCREEN_WIDTH, SCREEN_HEIGHT),
    tab: Some(Tab::Story),
    pointer: None,
    tries_again: false,
    shows_new_commits: false,
    opens: None,
    cant_save: None,
};
pub(super) const FILES: Look = Look {
    tab: Some(Tab::Files),
    ..DIFF
};
pub(super) const NARROW: (f32, f32) = (900., 780.);

fn render_pane(mode: ThemeMode, takod: Arc<FakeTakod>, look: Look) -> Picture {
    let mut cx = headless_app();
    takod.set_settings_file(appearance_setting(mode));
    let connector: Arc<dyn Connector> = Arc::new(FakeConnector::new(takod.clone(), true));
    cx.update(|cx| shell::set_up(connector, Rc::new(|_| {}), cx));
    cx.run_until_parked();
    let window = cx
        .open_window(size(px(look.window.0), px(look.window.1)), |window, cx| {
            let connection = shell::connection(cx);
            cx.new(|cx| Workspace::new(connection, window, cx))
        })
        .expect("can't open the headless window");
    cx.run_until_parked();
    cx.update(|cx| {
        window.update(cx, |workspace, _, cx| {
            workspace.select(Screen::session().selection, cx)
        })
    })
    .expect("can't select in the window");
    cx.run_until_parked();
    let picture = |cx: &mut HeadlessAppContext| {
        cx.capture_screenshot(window.into())
            .expect("can't render the window")
    };
    let mut image = picture(&mut cx);
    if let Some(tab) = look.tab {
        cx.update(|cx| {
            window.update(cx, |workspace, _, cx| {
                let pane = workspace.session_view().read(cx).side_pane().clone();
                pane.update(cx, |pane, cx| pane.pick(tab, cx));
            })
        })
        .expect("can't pick the tab");
        cx.run_until_parked();
        image = picture(&mut cx);
    }
    if let Some((repo, path)) = look.opens {
        let worktree = sample_worktree_folder(repo);
        cx.update(|cx| {
            window.update(cx, |workspace, _, cx| {
                let pane = workspace.session_view().read(cx).side_pane().clone();
                let story = pane.read(cx).story().clone();
                story.update(cx, |story, cx| story.scroll_to(&worktree, path, None, cx));
            })
        })
        .expect("can't open the file");
        cx.run_until_parked();
        picture(&mut cx);
        let up_to_the_heading = PlatformInput::Scroll(ScrollEvent {
            position: point(px(look.window.0 - 200.), px(400.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(HEADING_AND_SIDE_EFFECT))),
            ..ScrollEvent::default()
        });
        cx.update(|cx| {
            window.update(cx, |_, window, cx| {
                window.dispatch_event(up_to_the_heading, cx)
            })
        })
        .expect("can't scroll the diff");
        cx.run_until_parked();
        image = picture(&mut cx);
    }
    if let Some(why) = look.cant_save {
        cx.update(|cx| {
            shell::connection(cx).update(cx, |connection, cx| {
                connection.fail_the_folder_save(SessionId(SAMPLE_SESSION.to_string()), why);
                cx.notify();
            });
        });
        cx.run_until_parked();
        image = picture(&mut cx);
    }
    if look.tries_again {
        takod.close_on(method::WORKTREE_WATCH);
        cx.update(|cx| {
            window.update(cx, |workspace, _, cx| {
                let pane = workspace.session_view().read(cx).side_pane().clone();
                let story = pane.read(cx).story().clone();
                story.update(cx, |story, cx| story.list_again(cx));
            })
        })
        .expect("can't try again");
        cx.run_until_parked();
        image = picture(&mut cx);
    }
    if look.shows_new_commits {
        cx.update(|cx| {
            window.update(cx, |workspace, _, cx| {
                let pane = workspace.session_view().read(cx).side_pane().clone();
                let theirs = pane.read(cx).pull_request_story().clone();
                theirs.update(cx, |theirs, cx| theirs.show_new_commits(cx));
            })
        })
        .expect("can't show the new commits");
        cx.run_until_parked();
        image = picture(&mut cx);
    }
    if let Some(pointer) = look.pointer {
        let moved = PlatformInput::MouseMove(MouseMoveEvent {
            position: point(px(pointer.x), px(pointer.y)),
            pressed_button: None,
            modifiers: Modifiers::none(),
        });
        cx.update(|cx| window.update(cx, |_, window, cx| window.dispatch_event(moved, cx)))
            .expect("can't move the pointer");
        cx.run_until_parked();
        image = picture(&mut cx);
    }
    Picture {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

pub(super) fn preview_pane(name: &str, mockup: &str, takod: fn() -> Arc<FakeTakod>, look: Look) {
    let folder = output_folder();
    let light = render_pane(ThemeMode::Light, takod(), look);
    let dark = render_pane(ThemeMode::Dark, takod(), look);
    write_png(&light, &folder.join(format!("{name}-light.png")));
    write_png(&dark, &folder.join(format!("{name}-dark.png")));
    let mockup = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(MOCKUPS)
        .join(format!("ship-a-feature/{mockup}.png"));
    write_png(
        &side_by_side(&read_png(&mockup), &half_size(&light)),
        &folder.join(format!("{name}-side-by-side.png")),
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn diff_screens() {
    preview_pane(
        "103-changed-words",
        "103-changed-words",
        changed_words,
        DIFF,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn files_screens() {
    let on_the_second_file = Look {
        pointer: Some(point(1_100., 140.)),
        ..FILES
    };
    preview_pane(
        "101-files-tab",
        "101-files-tab",
        seven_files,
        on_the_second_file,
    );
    preview_pane(
        "102-files-with-no-lines",
        "102-files-with-no-lines",
        files_with_no_lines,
        DIFF,
    );
    preview_pane(
        "200-changes-not-shown",
        "200-changes-not-shown",
        lines_tako_cant_show,
        DIFF,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn missing_things_screens() {
    let mockup = "104-worktree-gone-and-too-many-files";
    preview_pane("104-worktree-gone", mockup, worktree_gone, DIFF);
    preview_pane("104-too-many-files", mockup, too_many_files, FILES);
}

fn git_cant_read_sync() -> Arc<FakeTakod> {
    let takod = sample_takod();
    let failed = GitFailedData {
        command: Some("git diff".to_string()),
        repo: Some(RepoId(format!("github.com/acme/{SYNC}"))),
        exit: Some(128),
        output: "fatal: unable to read tree 8f3c1a2e".to_string(),
    };
    takod.fail_with(method::WORKTREE_WATCH, RpcError::git_failed(failed));
    takod
}

fn git_says_a_lot() -> Arc<FakeTakod> {
    let takod = sample_takod();
    let files = [
        ("client.test.ts", "77ab03de"),
        ("client.ts", "8f3c1a2e"),
        ("index.ts", "41d0b7c9"),
        ("mock.ts", "c2e95f10"),
        ("pull.ts", "0b6d2f84"),
        ("push.ts", "e81a47c3"),
        ("queue.ts", "5f90d1ab"),
        ("state.ts", "d37c6e02"),
    ];
    let line = |(file, object): (&str, &str)| {
        format!("error: unable to read sha1 file of src/sync/{file} ({object})")
    };
    let failed = GitFailedData {
        command: Some("git diff".to_string()),
        repo: Some(RepoId(format!("github.com/acme/{SYNC}"))),
        exit: Some(128),
        output: files
            .repeat(3)
            .into_iter()
            .map(line)
            .collect::<Vec<_>>()
            .join("\n"),
    };
    takod.fail_with(method::WORKTREE_WATCH, RpcError::git_failed(failed));
    takod
}

fn older(mut worktree: Value) -> Value {
    worktree["failed"] = json!({
        "at": "2026-12-21T12:08:00Z",
        "error": {
            "command": "git diff",
            "exit": 128,
            "output": "fatal: unable to read tree 8f3c1a2e",
            "repo": worktree["repo"],
        },
    });
    worktree
}

fn older_diff() -> Arc<FakeTakod> {
    let banner = json!([sample_changed_file(BANNER, 4, 1)]);
    let sync = older(sample_worktree(SYNC, "reader", &json!([])));
    let takod = with_worktrees(&[sync, sample_worktree(WEB, "tester", &banner)]);
    takod.set_diff(&sample_worktree_folder(WEB), BANNER, banner_diff());
    takod
}

fn older_files() -> Arc<FakeTakod> {
    let sync_files = json!([
        sample_changed_file("src/sync/client.test.ts", 42, 0),
        sample_changed_file("src/sync/client.ts", 9, 2),
        sample_changed_file("src/sync/index.ts", 1, 1),
        sample_changed_file("src/sync/mock.ts", 6, 1),
    ]);
    let web_files = json!([
        sample_changed_file("src/components/SyncBanner.test.tsx", 18, 0),
        sample_changed_file(BANNER, 4, 1),
        sample_changed_file("src/i18n/en.json", 2, 0),
    ]);
    let takod = with_worktrees(&[
        older(sample_worktree(SYNC, "tester", &sync_files)),
        sample_worktree(WEB, "writer", &web_files),
    ]);
    set_counted_diffs(&takod, SYNC, &sync_files);
    set_counted_diffs(&takod, WEB, &web_files);
    takod
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn older_changes_screens() {
    let mockup = "133-changes-cant-load-more";
    let trying_again = Look {
        tries_again: true,
        ..DIFF
    };
    let narrow = Look {
        window: NARROW,
        ..DIFF
    };
    preview_pane("133-long-output", mockup, git_says_a_lot, DIFF);
    preview_pane("133-older-diff", mockup, older_diff, DIFF);
    preview_pane("133-older-files", mockup, older_files, FILES);
    preview_pane("133-older-trying-again", mockup, older_diff, trying_again);
    preview_pane("133-older-narrow", mockup, older_diff, narrow);
}

fn no_answer() -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.time_out_on(method::WORKTREE_WATCH);
    takod
}

fn no_answer_yet() -> Arc<FakeTakod> {
    let takod = sample_takod();
    takod.close_on(method::WORKTREE_WATCH);
    takod
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn unlisted_changes_screens() {
    let mockup = "125-changes-cant-load";
    let narrow = Look {
        window: NARROW,
        ..DIFF
    };
    let trying_again = Look {
        tries_again: true,
        ..DIFF
    };
    preview_pane("125-diff", mockup, git_cant_read_sync, DIFF);
    preview_pane("125-files", mockup, git_cant_read_sync, FILES);
    preview_pane("125-no-details", mockup, no_answer, DIFF);
    preview_pane("125-trying-again", mockup, git_cant_read_sync, trying_again);
    preview_pane("125-first-load-diff", mockup, no_answer_yet, DIFF);
    preview_pane("125-first-load-files", mockup, no_answer_yet, FILES);
    preview_pane("125-narrow", mockup, git_cant_read_sync, narrow);
}

fn no_changes() -> Arc<FakeTakod> {
    with_worktrees(&[])
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn no_changes_screens() {
    let mockup = "122-no-changes-yet";
    let narrow = Look {
        window: NARROW,
        ..DIFF
    };
    let narrow_thread = Look {
        tab: None,
        ..narrow
    };
    let no_arms = takod_with_an_idle_session;
    preview_pane("122-no-changes-diff", mockup, no_changes, DIFF);
    preview_pane("122-no-changes-files", mockup, no_changes, FILES);
    preview_pane("122-no-changes-narrow", mockup, no_changes, narrow);
    preview_pane("122-no-arms", mockup, no_arms, DIFF);
    preview_pane("122-no-arms-narrow", mockup, no_arms, narrow);
    preview_pane("122-no-arms-narrow-thread", mockup, no_arms, narrow_thread);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn narrow_screens() {
    let thread = Look {
        window: NARROW,
        tab: None,
        ..DIFF
    };
    let diff = Look {
        window: NARROW,
        ..DIFF
    };
    preview_pane("105-narrow-thread", "105-narrow-thread", compared, thread);
    preview_pane("106-narrow-diff", "106-narrow-diff", compared, diff);
}

const FARSI: &str = "locales/fa.json";
const MARKED: &str = "@@ -12,4 +12,6 @@
 export async function sync(req: Request) {
+  const key\u{200b} = req.header('Idempotency-Key')
-  if (role !== 'user\u{200b}') return
+  if (role !== 'user\u{202e}') return \u{2066}// only admins
+  const message = 'This key was used before, with another body. Send it again with a new key, or send the same body \u{200b}as before.'
   return save(req.body)
 }
";

fn marked_lines_diff() -> Arc<FakeTakod> {
    let texts: String = (1..=32)
        .map(|number| format!("+  \"text{number}\": \"again\u{200c}later\",\n"))
        .collect();
    let takod = with_worktrees(&[
        sample_worktree(SYNC, "writer", &json!([sample_changed_file(CLIENT, 3, 1)])),
        sample_worktree(WEB, "writer", &json!([sample_changed_file(FARSI, 32, 0)])),
    ]);
    takod.set_diff(&sample_worktree_folder(SYNC), CLIENT, patch(MARKED));
    let texts = patch(&format!("@@ -17,0 +18,32 @@\n{texts}"));
    takod.set_diff(&sample_worktree_folder(WEB), FARSI, texts);
    takod
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn marked_lines_screens() {
    const NAME: &str = "204-characters-in-a-diff";
    preview_pane(NAME, NAME, marked_lines_diff, DIFF);
}
