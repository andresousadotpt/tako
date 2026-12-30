use std::path::Path;

use gpui::{Pixels, TestAppContext, px};
use serde_json::json;
use tako_protocol::diff::FileDiff;
use tako_protocol::method;
use tako_protocol::task::Task;
use tako_testkit::sample_task;

use super::super::Harness;
use super::super::plan::{open, takod_with};
use super::super::side_pane::scroll;
use super::pins::bounds;
use super::{CLIENT, WORKTREE, arms, changed};

const ROW_UNDER_A_LINE: Pixels = px(26.);
const ZERO_WIDTH: char = '\u{200b}';

fn diff(patch: &str, revision: u64) -> FileDiff {
    FileDiff {
        patch: patch.to_string(),
        revision,
        ..FileDiff::default()
    }
}

fn show(task: &Task, patch: &str, cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(task, arms());
    takod.set_reply(method::WORKTREE_WATCH, changed(CLIENT));
    takod.set_diff(Path::new(WORKTREE), CLIENT, diff(patch, 1));
    let harness = open(takod, cx);
    cx.run_until_parked();
    harness
}

fn marks_at(side: &str, line: usize) -> String {
    format!("marks-{side}-{line}-{WORKTREE}/{CLIENT}")
}

fn has_marks(harness: &Harness, side: &str, line: usize, cx: &mut TestAppContext) -> bool {
    bounds(harness, marks_at(side, line), cx).is_some()
}

#[gpui::test]
fn only_changed_lines_with_hidden_characters_get_a_row(cx: &mut TestAppContext) {
    let patch = format!(
        "@@ -40,2 +40,3 @@\n const a{ZERO_WIDTH} = 1\n-const b{ZERO_WIDTH} = 2\n+const b = 2\n+const c{ZERO_WIDTH} = 3\n"
    );
    let harness = show(&sample_task("compare-open"), &patch, cx);
    let marked = [
        ("old", 40),
        ("new", 40),
        ("old", 41),
        ("new", 41),
        ("new", 42),
    ]
    .map(|(side, line)| has_marks(&harness, side, line, cx));
    assert_eq!(marked, [false, false, true, false, true]);
}

#[gpui::test]
fn the_marks_come_before_the_pin_of_the_same_line(cx: &mut TestAppContext) {
    let line = format!("  key: batch{ZERO_WIDTH}.id,");
    let mut task = sample_task("compare-open");
    task.compares[0].pins[0].text = line.clone();
    let patch = format!("@@ -40,1 +40,2 @@\n sync() {{\n+{line}\n");
    let harness = show(&task, &patch, cx);
    let pin = format!("pins-new-41-{WORKTREE}/{CLIENT}-0");
    let pin = bounds(&harness, pin, cx).unwrap();
    let marks = bounds(&harness, marks_at("new", 41), cx).unwrap();
    assert!(marks.bottom() <= pin.top(), "{marks:?} {pin:?}");
    assert_eq!(pin.center().y - marks.center().y, ROW_UNDER_A_LINE);
}

#[gpui::test]
fn after_twenty_rows_a_count_takes_their_place(cx: &mut TestAppContext) {
    let lines = format!("+a{ZERO_WIDTH}\n").repeat(32);
    let patch = format!("@@ -0,0 +1,32 @@\n{lines}");
    let harness = show(&sample_task("compare-open"), &patch, cx);
    assert!(has_marks(&harness, "new", 1, cx));
    scroll(&harness, -5_000., cx);
    assert!(harness.is_on_screen("more-marked-lines", cx));
    assert!(has_marks(&harness, "new", 20, cx));
    assert!(!has_marks(&harness, "new", 21, cx));
}

#[gpui::test]
fn a_new_revision_brings_its_own_marks(cx: &mut TestAppContext) {
    let marked = format!("@@ -1 +1 @@\n-a\n+b{ZERO_WIDTH}\n");
    let harness = show(&sample_task("compare-open"), &marked, cx);
    assert!(has_marks(&harness, "new", 1, cx));
    let clean = diff("@@ -1 +1 @@\n-a\n+b\n", 2);
    harness.takod.set_diff(Path::new(WORKTREE), CLIENT, clean);
    let mut newer = changed(CLIENT)["worktrees"][0].take();
    newer["files"][0]["revision"] = json!(2);
    newer["revision"] = json!(2);
    harness
        .takod
        .notify_app(method::WORKTREE_CHANGED, Some(newer));
    cx.run_until_parked();
    assert!(!has_marks(&harness, "new", 1, cx));
}
