use std::path::Path;

use gpui::{Bounds, Pixels, TestAppContext, VisualTestContext, px};
use tako_protocol::diff::FileDiff;
use tako_protocol::method;
use tako_protocol::task::Task;
use tako_testkit::sample_task;

use super::super::Harness;
use super::super::plan::{open, send_task, takod_with};
use super::super::side_pane::narrow::resize;
use super::{CLIENT, WORKTREE, arms, changed};

const SHORT_PATH: &str = "a.ts";
const LONG_PATH: &str = "packages/service/src/features/sync/transport/retries/client.ts";
const PATCH: &str = "@@ -40,3 +40,6 @@
 export async function sync(batch: Change[]) {
-  const res = await push(batch)
+  const res = await withRetry(() => push(batch), {
+    tries: 3,
+    key: batch.id,
+  })
 }
";
const LINE_HEIGHT: Pixels = px(19.);

fn show(task: &Task, path: &str, cx: &mut TestAppContext) -> Harness {
    let takod = takod_with(task, arms());
    takod.set_reply(method::WORKTREE_WATCH, changed(path));
    let diff = FileDiff {
        patch: PATCH.to_string(),
        revision: 1,
        ..FileDiff::default()
    };
    takod.set_diff(Path::new(WORKTREE), path, diff);
    let harness = open(takod, cx);
    cx.run_until_parked();
    harness
}

fn lines_gone(path: &str) -> Task {
    let mut task = sample_task("compare-open");
    for pin in &mut task.compares[0].pins {
        pin.path = path.to_string();
        pin.text = "gone".to_string();
    }
    task
}

fn on_the_line(line: usize) -> String {
    format!("pins-new-{line}-{WORKTREE}/{CLIENT}-0")
}

fn on_the_header(number: usize, path: &str) -> String {
    format!("pin-header-{number}-{WORKTREE}/{path}")
}

pub(super) fn bounds(
    harness: &Harness,
    selector: String,
    cx: &mut TestAppContext,
) -> Option<Bounds<Pixels>> {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.debug_bounds(selector.leak())
}

#[gpui::test]
fn each_pin_sits_under_its_line(cx: &mut TestAppContext) {
    let harness = show(&sample_task("compare-open"), CLIENT, cx);
    let guess = bounds(&harness, on_the_line(41), cx).unwrap();
    let surprise = bounds(&harness, on_the_line(43), cx).unwrap();
    assert!(surprise.top() - guess.top() > LINE_HEIGHT * 2.);
    assert_eq!(bounds(&harness, on_the_header(0, CLIENT), cx), None);
}

#[gpui::test]
fn a_pin_whose_line_goes_moves_to_the_header(cx: &mut TestAppContext) {
    let harness = show(&sample_task("compare-open"), CLIENT, cx);
    send_task(&harness, &lines_gone(CLIENT), cx);
    assert_eq!(bounds(&harness, on_the_line(41), cx), None);
    let guess = bounds(&harness, on_the_header(0, CLIENT), cx).unwrap();
    let surprise = bounds(&harness, on_the_header(1, CLIENT), cx).unwrap();
    assert!(guess.right() < surprise.left());
    harness.click("compare-guess", cx);
    assert!(bounds(&harness, on_the_header(0, CLIENT), cx).is_some());
}

fn width_of_a_header_pin(path: &str, cx: &mut TestAppContext) -> Pixels {
    let mut one_pin = lines_gone(path);
    one_pin.compares[0].pins.truncate(1);
    let harness = show(&one_pin, path, cx);
    resize(&harness, 1_440., cx);
    let pin = bounds(&harness, on_the_header(0, path), cx).unwrap();
    pin.size.width
}

#[gpui::test]
fn pins_on_the_header_get_short_when_the_path_needs_the_room(cx: &mut TestAppContext) {
    let whole = width_of_a_header_pin(SHORT_PATH, cx);
    let short = width_of_a_header_pin(LONG_PATH, cx);
    assert!(short < whole, "{short} is not under {whole}");
}

#[gpui::test]
fn hidden_characters_in_the_path_take_room_from_the_pins(cx: &mut TestAppContext) {
    let whole = width_of_a_header_pin(SHORT_PATH, cx);
    let marks_as_long_as_the_path = LONG_PATH.len() / "<U+200B>".len();
    let hidden = "\u{200b}".repeat(marks_as_long_as_the_path);
    let short = width_of_a_header_pin(&format!("{hidden}{SHORT_PATH}"), cx);
    assert!(short < whole, "{short} is not under {whole}");
}

#[gpui::test]
fn a_task_with_no_compare_has_no_pin(cx: &mut TestAppContext) {
    let harness = show(&sample_task("plan-running"), CLIENT, cx);
    assert_eq!(bounds(&harness, on_the_line(41), cx), None);
    assert_eq!(bounds(&harness, on_the_header(0, CLIENT), cx), None);
}
