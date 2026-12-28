use std::fmt::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AppContext, Bounds, Entity, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, px, size,
};
use gpui_component::diff::DiffSide;
use serde_json::{Value, json};
use tako_protocol::diff::{FileDiff, NoLines, NoText};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::{API_FOLDER, Harness, api_session, listed_arm, ready_agent, session};
use crate::parts::file_header::FileNote;
use crate::story_body::Body;
use crate::story_list::LineCounts;
use crate::story_view::StoryView;

mod empty;
mod evidence;
mod first_load;
pub mod narrow;
mod older;
mod plain_folder;
mod reading_time;
mod scratch;
mod states;
mod story;
mod unlisted;

const API: &str = "/w/api";
const WEB: &str = "/w/web";

struct Change {
    path: &'static str,
    changed_lines: u32,
    revision: u64,
}

fn change(path: &'static str, changed_lines: u32) -> Change {
    Change {
        path,
        changed_lines,
        revision: 1,
    }
}

fn worktree(folder: &str, arm: &str, changes: &[Change]) -> Value {
    let revision = changes.iter().map(|change| change.revision).max();
    let files: Vec<Value> = changes
        .iter()
        .map(|change| {
            json!({
                "path": change.path,
                "old_path": null,
                "status": "modified",
                "added": change.changed_lines,
                "removed": 1,
                "uncommitted": true,
                "revision": change.revision,
            })
        })
        .collect();
    json!({
        "worktree": folder,
        "session": "api",
        "repo": format!("github.com/acme{}", folder.strip_prefix("/w").unwrap_or(folder)),
        "arms": [arm],
        "branch": "tako/api",
        "base": "a",
        "head": "b",
        "files": files,
        "more_files": 0,
        "revision": revision.unwrap_or(1),
        "watching": "events",
        "read_at": "2026-12-21T12:04:00Z",
    })
}

fn diff(changed_lines: u32, revision: u64) -> FileDiff {
    let mut patch = format!(
        "@@ -1,2 +1,{} @@\n first line\n-old line\n",
        changed_lines + 1
    );
    for line in 0..changed_lines {
        writeln!(patch, "+new line {line}").unwrap();
    }
    FileDiff {
        patch,
        revision,
        ..FileDiff::default()
    }
}

fn takod_with(worktrees: &[Value]) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(
        method::SESSION_GET,
        api_session(vec![
            listed_arm("reader", "claude-code", false),
            listed_arm("writer", "claude-code", true),
        ]),
    );
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod.set_reply(method::WORKTREE_WATCH, json!({"worktrees": worktrees}));
    takod
}

fn open(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    harness
}

fn story(harness: &Harness, cx: &mut TestAppContext) -> Entity<StoryView> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let pane = workspace.session_view().read(cx).side_pane();
            pane.read(cx).story().clone()
        })
        .unwrap()
}

fn shown_counts(harness: &Harness, cx: &mut TestAppContext) -> String {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let pane = workspace.session_view().read(cx).side_pane();
            pane.read(cx)
                .shown_counts(cx)
                .unwrap_or_default()
                .to_string()
        })
        .unwrap()
}

fn top_line(harness: &Harness, cx: &mut TestAppContext) -> (String, usize) {
    let story = story(harness, cx);
    cx.read_entity(&story, |story, cx| {
        let top = story.diff().read(cx).top_visible_line(DiffSide::Modified);
        let top = top.expect("no line is in view");
        (top.path().to_string(), top.line())
    })
}

fn added_lines(harness: &Harness, place: usize, cx: &mut TestAppContext) -> usize {
    let story = story(harness, cx);
    cx.read_entity(&story, |story, cx| {
        let key = story.list().keys().nth(place).expect("no such file");
        let files = story.diff().read(cx).files();
        let shown = files.iter().find(|file| file.path() == key);
        shown.map_or(0, |file| file.additions())
    })
}

fn note(harness: &Harness, folder: &str, path: &str, cx: &mut TestAppContext) -> Option<FileNote> {
    let story = story(harness, cx);
    cx.read_entity(&story, |story, _| story.file_note(Path::new(folder), path))
}

fn counts(added: u32, removed: u32) -> Option<FileNote> {
    Some(FileNote::Counts(LineCounts { added, removed }))
}

fn body(harness: &Harness, key: &str, cx: &mut TestAppContext) -> Option<Body> {
    let story = story(harness, cx);
    cx.read_entity(&story, |story, _| story.body(key))
}

fn shown_file_count(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let pane = workspace.session_view().read(cx).side_pane();
            let count = pane.read(cx).shown_file_count(cx);
            count.map(|count| count.to_string())
        })
        .unwrap()
}

fn read_files(harness: &Harness) -> Vec<String> {
    harness
        .takod
        .sent(method::DIFF_GET)
        .iter()
        .map(|asked| {
            let part = |name: &str| asked[name].as_str().unwrap_or_default().to_string();
            format!("{}/{}", part("worktree"), part("path"))
        })
        .collect()
}

fn read_files_a_to_z(harness: &Harness) -> Vec<String> {
    let mut read = read_files(harness);
    read.sort();
    read
}

pub(super) fn bounds(
    harness: &Harness,
    selector: &'static str,
    cx: &mut TestAppContext,
) -> Bounds<Pixels> {
    VisualTestContext::from_window(harness.window(cx).into(), cx)
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("nothing on screen is named {selector}"))
}

pub(super) fn scroll(harness: &Harness, distance: f32, cx: &mut TestAppContext) {
    let pane = bounds(harness, "side-pane", cx);
    scroll_at(harness, pane.center(), distance, cx);
}

pub(super) fn scroll_at(
    harness: &Harness,
    position: Point<Pixels>,
    distance: f32,
    cx: &mut TestAppContext,
) {
    VisualTestContext::from_window(harness.window(cx).into(), cx).simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(distance))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_diff_tab_counts_the_lines_of_every_file(cx: &mut TestAppContext) {
    let takod = takod_with(&[
        worktree(API, "reader", &[change("a.ts", 9), change("b.ts", 2)]),
        worktree(WEB, "writer", &[change("a.ts", 4)]),
    ]);
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("diff-tab", cx));
    assert_eq!(shown_counts(&harness, cx), "+15 −3");
}

#[gpui::test]
fn a_header_shows_the_counts_or_the_arm_that_works_on_it(cx: &mut TestAppContext) {
    let takod = takod_with(&[
        worktree(API, "reader", &[change("a.ts", 9)]),
        worktree(WEB, "writer", &[change("a.ts", 4)]),
    ]);
    takod.set_diff(Path::new(API), "a.ts", diff(9, 1));
    takod.set_diff(Path::new(WEB), "a.ts", diff(4, 1));
    let harness = open(takod, cx);
    assert_eq!(note(&harness, API, "a.ts", cx), counts(9, 1));
    assert_eq!(
        note(&harness, WEB, "a.ts", cx),
        Some(FileNote::WorkingOnIt("writer is on it".to_string()))
    );

    let ended = json!({"arm": "writer", "stop_reason": "end_turn"});
    harness
        .takod
        .notify_app(method::ARM_TURN_ENDED, Some(ended));
    cx.run_until_parked();
    assert_eq!(note(&harness, WEB, "a.ts", cx), counts(4, 1));
}

#[gpui::test]
fn a_file_with_the_same_path_in_two_repos_shows_twice(cx: &mut TestAppContext) {
    let takod = takod_with(&[
        worktree(API, "reader", &[change("src/index.ts", 2)]),
        worktree(WEB, "writer", &[change("src/index.ts", 5)]),
    ]);
    takod.set_diff(Path::new(API), "src/index.ts", diff(2, 1));
    takod.set_diff(Path::new(WEB), "src/index.ts", diff(5, 1));
    let harness = open(takod, cx);
    let api = bounds(&harness, "file-/w/api/src/index.ts", cx);
    let web = bounds(&harness, "file-/w/web/src/index.ts", cx);
    assert!(api.bottom() < web.top());
    assert_eq!(added_lines(&harness, 0, cx), 2);
    assert_eq!(added_lines(&harness, 1, cx), 5);
}

#[gpui::test]
fn only_a_file_with_a_new_revision_loads_again(cx: &mut TestAppContext) {
    let takod = takod_with(&[worktree(
        API,
        "writer",
        &[change("a.ts", 2), change("b.ts", 2)],
    )]);
    takod.set_diff(Path::new(API), "a.ts", diff(2, 1));
    takod.set_diff(Path::new(API), "b.ts", diff(2, 1));
    let harness = open(takod, cx);
    assert_eq!(read_files_a_to_z(&harness), ["/w/api/a.ts", "/w/api/b.ts"]);

    harness.takod.set_diff(Path::new(API), "b.ts", diff(7, 2));
    let newer = Change {
        revision: 2,
        ..change("b.ts", 7)
    };
    let changed = worktree(API, "writer", &[change("a.ts", 2), newer]);
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(changed));
    cx.run_until_parked();
    assert_eq!(
        read_files_a_to_z(&harness),
        ["/w/api/a.ts", "/w/api/b.ts", "/w/api/b.ts"]
    );
    assert_eq!(added_lines(&harness, 0, cx), 2);
    assert_eq!(added_lines(&harness, 1, cx), 7);
    assert_eq!(shown_counts(&harness, cx), "+9 −2");
}

#[gpui::test]
fn you_keep_your_place_when_a_file_above_grows(cx: &mut TestAppContext) {
    let takod = takod_with(&[worktree(
        API,
        "writer",
        &[change("a.ts", 5), change("b.ts", 300)],
    )]);
    takod.set_diff(Path::new(API), "a.ts", diff(5, 1));
    takod.set_diff(Path::new(API), "b.ts", diff(300, 1));
    let harness = open(takod, cx);
    scroll(&harness, -2000., cx);
    let place = top_line(&harness, cx);
    assert_eq!(place.0, "/w/api/b.ts");
    assert!(place.1 > 50, "{place:?}");

    harness.takod.set_diff(Path::new(API), "a.ts", diff(80, 2));
    let newer = Change {
        revision: 2,
        ..change("a.ts", 80)
    };
    let changed = worktree(API, "writer", &[newer, change("b.ts", 300)]);
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(changed));
    cx.run_until_parked();
    assert_eq!(added_lines(&harness, 0, cx), 80);
    assert_eq!(top_line(&harness, cx), place);
}

#[gpui::test]
fn the_diff_scrolls_with_the_pointer_on_a_header(cx: &mut TestAppContext) {
    let takod = takod_with(&[worktree(API, "writer", &[change("a.ts", 300)])]);
    takod.set_diff(Path::new(API), "a.ts", diff(300, 1));
    let harness = open(takod, cx);
    let header = bounds(&harness, "file-/w/api/a.ts", cx);
    scroll_at(&harness, header.center(), -500., cx);
    assert!(top_line(&harness, cx).1 > 10);
}

#[gpui::test]
fn the_first_header_stays_when_its_file_loads(cx: &mut TestAppContext) {
    let takod = takod_with(&[worktree(
        API,
        "writer",
        &[change("a.ts", 60), change("b.ts", 60)],
    )]);
    takod.set_diff(Path::new(API), "a.ts", diff(60, 1));
    takod.set_diff(Path::new(API), "b.ts", diff(60, 1));
    let harness = open(takod, cx);
    let tabs = bounds(&harness, "diff-tab", cx);
    let header = bounds(&harness, "file-/w/api/a.ts", cx);
    assert!(header.top() - tabs.bottom() < px(12.), "{header:?}");
    assert_eq!(top_line(&harness, cx), ("/w/api/a.ts".to_string(), 1));
}

#[gpui::test]
fn only_files_you_reach_are_loaded(cx: &mut TestAppContext) {
    let mut listed = worktree(API, "writer", &[change("a.ts", 1)]);
    let files: Vec<Value> = (0..100)
        .map(|file| {
            let mut changed = listed["files"][0].clone();
            changed["path"] = json!(format!("file_{file:02}.ts"));
            changed
        })
        .collect();
    listed["files"] = json!(files);
    let harness = open(takod_with(&[listed]), cx);
    let last = "/w/api/file_99.ts".to_string();
    let read = read_files(&harness);
    assert!(read.contains(&"/w/api/file_00.ts".to_string()));
    assert!(read.len() < 50, "{} files were loaded", read.len());
    assert!(!read.contains(&last));

    let story = story(&harness, cx);
    story.update(cx, |story, cx| {
        story.scroll_to(Path::new(API), "file_99.ts", None, cx);
    });
    cx.run_until_parked();
    let read = read_files(&harness);
    assert!(read.contains(&last));
    assert!(read.len() < 100, "{} files were loaded", read.len());
}

#[gpui::test]
fn a_reply_with_an_old_revision_isnt_asked_for_again(cx: &mut TestAppContext) {
    let takod = takod_with(&[worktree(API, "writer", &[change("a.ts", 2)])]);
    takod.set_diff(Path::new(API), "a.ts", diff(2, 0));
    let harness = open(takod, cx);
    assert_eq!(read_files(&harness).len(), 1);
    assert_eq!(added_lines(&harness, 0, cx), 2);
}

#[gpui::test]
fn a_click_in_files_scrolls_the_diff_to_the_file(cx: &mut TestAppContext) {
    let paths = ["a.ts", "b.ts", "c.ts"];
    let takod = takod_with(&[worktree(
        API,
        "writer",
        &paths.map(|path| change(path, 300)),
    )]);
    for path in paths {
        takod.set_diff(Path::new(API), path, diff(300, 1));
    }
    let harness = open(takod, cx);
    harness.click("files-tab", cx);
    assert!(!harness.is_on_screen("file-/w/api/a.ts", cx));
    harness.click("file-row-/w/api/b.ts", cx);
    let tabs = bounds(&harness, "diff-tab", cx);
    let header = bounds(&harness, "file-/w/api/b.ts", cx);
    assert!(header.top() - tabs.bottom() < px(12.), "{header:?}");
    assert_eq!(top_line(&harness, cx).0, "/w/api/b.ts");
}

#[gpui::test]
fn the_app_watches_only_the_session_on_screen(cx: &mut TestAppContext) {
    let harness = open(
        takod_with(&[worktree(API, "writer", &[change("a.ts", 2)])]),
        cx,
    );
    let watched = |harness: &Harness| -> Vec<Value> {
        let sent = harness.takod.sent(method::WORKTREE_WATCH);
        sent.iter().map(|sent| sent["session"].clone()).collect()
    };
    assert_eq!(watched(&harness), [json!("api")]);
    harness.click("new-session", cx);
    assert_eq!(watched(&harness), [json!("api"), Value::Null]);
    harness.click("session-api", cx);
    assert_eq!(watched(&harness), [json!("api"), Value::Null, json!("api")]);
    assert!(harness.is_on_screen("side-pane", cx));
}

#[gpui::test]
fn the_diff_stays_while_the_app_reconnects(cx: &mut TestAppContext) {
    let takod = takod_with(&[worktree(API, "writer", &[change("a.ts", 300)])]);
    takod.set_diff(Path::new(API), "a.ts", diff(300, 1));
    let harness = open(takod, cx);
    scroll(&harness, -2000., cx);
    let place = top_line(&harness, cx);

    harness.takod.close();
    cx.run_until_parked();
    assert!(harness.is_on_screen("side-pane", cx));
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::WORKTREE_WATCH), 2);
    assert_eq!(top_line(&harness, cx), place);
    assert_eq!(read_files(&harness).len(), 1);
}

#[gpui::test]
fn you_keep_your_place_when_files_change_while_you_look_at_files(cx: &mut TestAppContext) {
    let files = |a: u64, b: u64| {
        let at = |path, revision: u64| Change {
            revision,
            ..change(path, 5 * revision as u32)
        };
        worktree(
            API,
            "writer",
            &[at("a.ts", a), at("b.ts", b), change("c.ts", 300)],
        )
    };
    let takod = takod_with(&[files(1, 1)]);
    takod.set_diff(Path::new(API), "a.ts", diff(5, 1));
    takod.set_diff(Path::new(API), "b.ts", diff(5, 1));
    takod.set_diff(Path::new(API), "c.ts", diff(300, 1));
    let harness = open(takod, cx);
    scroll(&harness, -2000., cx);
    let place = top_line(&harness, cx);
    assert_eq!(place.0, "/w/api/c.ts");

    harness.click("files-tab", cx);
    for (path, a, b) in [("a.ts", 20, 1), ("b.ts", 20, 21)] {
        let revision = a.max(b);
        harness
            .takod
            .set_diff(Path::new(API), path, diff(5 * revision as u32, revision));
        harness
            .takod
            .notify_app(method::WORKTREE_CHANGED, Some(files(a, b)));
        cx.run_until_parked();
    }
    harness.click("diff-tab", cx);
    assert_eq!(added_lines(&harness, 0, cx), 100);
    assert_eq!(added_lines(&harness, 1, cx), 105);
    assert_eq!(top_line(&harness, cx), place);
}
