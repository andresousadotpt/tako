use std::path::Path;

use gpui::{Context, Pixels, TestAppContext, VisualTestContext};
use serde_json::json;
use tako_protocol::RpcError;
use tako_protocol::method;
use tako_protocol::task::{CompareState, GuessPart, ResultPart, Task};
use tako_testkit::sample_task;

use super::plan::{open, open_task, press, send_task, takod_with};
use super::side_pane::narrow::resize;
use super::{Harness, listed_arm, type_in_composer};
use crate::session_view::SessionView;

mod marks;
mod pins;

const WORKTREE: &str = "/w/.worktrees/writer-1";
const CLIENT: &str = "src/sync/client.ts";

pub fn changed(path: &str) -> serde_json::Value {
    json!({"worktrees": [{
        "worktree": WORKTREE,
        "session": "retry",
        "repo": "github.com/example/sync-service",
        "arms": ["writer-1"],
        "branch": "tako/retry",
        "base": "a",
        "head": "b",
        "files": [{
            "path": path,
            "old_path": null,
            "status": "modified",
            "added": 9,
            "removed": 2,
            "uncommitted": true,
            "revision": 1,
        }],
        "more_files": 0,
        "revision": 1,
        "watching": "events",
        "read_at": "2026-12-21T12:04:00Z",
    }]})
}

fn read_view<T>(
    harness: &Harness,
    cx: &mut TestAppContext,
    read: impl FnOnce(&SessionView, &mut Context<SessionView>) -> T,
) -> T {
    harness
        .window(cx)
        .update(cx, |workspace, _, cx| {
            let view = workspace.session_view().clone();
            view.update(cx, |view, cx| read(view, cx))
        })
        .unwrap()
}

pub(super) fn height_of(
    harness: &Harness,
    selector: &'static str,
    cx: &mut TestAppContext,
) -> Pixels {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    window.debug_bounds(selector).unwrap().size.height
}

fn arms() -> Vec<serde_json::Value> {
    vec![
        listed_arm("tester-1", "claude-code", false),
        listed_arm("writer-1", "claude-code", false),
    ]
}

fn open_compare(cx: &mut TestAppContext) -> Harness {
    open_task(&sample_task("compare-open"), arms(), cx)
}

fn right() -> Task {
    let mut task = sample_task("compare-open");
    for part in &mut task.compares[0].result {
        part.surprise = false;
    }
    task
}

fn closed() -> Task {
    let mut task = sample_task("compare-open");
    task.compares[0].state = CompareState::Closed;
    task
}

fn many_files() -> Task {
    let mut task = sample_task("compare-open");
    let compare = &mut task.compares[0];
    compare.guess = vec![GuessPart {
        text: "src/0.ts".to_string(),
        right: true,
    }];
    compare.result = (0..8)
        .map(|index| ResultPart {
            text: format!("src/{index}.ts"),
            surprise: index > 0,
        })
        .collect();
    task
}

#[gpui::test]
fn a_compare_comes_after_the_arm_chips(cx: &mut TestAppContext) {
    let harness = open_compare(cx);
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let chips = window.debug_bounds("arm-chips").unwrap();
    let card = window.debug_bounds("compare-card").unwrap();
    assert!(chips.bottom() < card.top());
}

#[gpui::test]
fn a_guess_nobody_checked_shows_both_sides_until_got_it(cx: &mut TestAppContext) {
    let mut task = sample_task("compare-open");
    task.compares[0].not_checked = true;
    let harness = open_task(&task, arms(), cx);
    for part in [
        "compare-not-checked",
        "compare-guess",
        "compare-result",
        "got-it",
    ] {
        assert!(harness.is_on_screen(part, cx), "{part}");
    }
}

#[gpui::test]
fn a_right_guess_starts_folded_and_a_click_opens_it(cx: &mut TestAppContext) {
    let harness = open_task(&right(), arms(), cx);
    assert!(harness.is_on_screen("compare-head", cx));
    assert!(!harness.is_on_screen("compare-guess", cx));
    harness.click("compare-head", cx);
    assert!(harness.is_on_screen("compare-guess", cx));
    harness.click("compare-head", cx);
    assert!(!harness.is_on_screen("compare-guess", cx));
}

#[gpui::test]
fn space_folds_a_compare_that_arrives(cx: &mut TestAppContext) {
    let harness = open_task(&sample_task("plan-running"), arms(), cx);
    send_task(&harness, &sample_task("compare-open"), cx);
    assert!(harness.is_on_screen("compare-guess", cx));
    press(&harness, "space", cx);
    assert!(!harness.is_on_screen("compare-guess", cx));
    press(&harness, "space", cx);
    assert!(harness.is_on_screen("compare-guess", cx));
}

#[gpui::test]
fn a_compare_doesnt_take_the_focus_while_you_type(cx: &mut TestAppContext) {
    let harness = open_task(&sample_task("plan-running"), arms(), cx);
    type_in_composer(&harness, "Use a", cx);
    send_task(&harness, &sample_task("compare-open"), cx);
    press(&harness, "space", cx);
    assert!(harness.is_on_screen("compare-guess", cx));
}

#[gpui::test]
fn got_it_closes_the_compare_and_folds_it(cx: &mut TestAppContext) {
    let harness = open_compare(cx);
    harness.click("got-it", cx);
    assert_eq!(
        harness.takod.sent(method::TASK_CLOSE_COMPARE),
        [json!({"session": "retry", "task": "task-1", "compare": "c1"})]
    );
    send_task(&harness, &closed(), cx);
    assert!(harness.is_on_screen("compare-head", cx));
    assert!(!harness.is_on_screen("got-it", cx));
}

#[gpui::test]
fn a_closed_compare_opens_with_no_got_it(cx: &mut TestAppContext) {
    let harness = open_task(&closed(), arms(), cx);
    assert!(!harness.is_on_screen("compare-guess", cx));
    harness.click("compare-head", cx);
    assert!(harness.is_on_screen("compare-guess", cx));
    assert!(harness.is_on_screen("follow-up", cx));
    assert!(!harness.is_on_screen("got-it", cx));
}

#[gpui::test]
fn an_error_shows_under_the_card_until_you_try_something_else(cx: &mut TestAppContext) {
    let harness = open_compare(cx);
    let refusal = RpcError::plan_changed(tako_protocol::task::PlanChangedReason::State);
    harness.takod.fail_with(method::TASK_CLOSE_COMPARE, refusal);
    harness.click("got-it", cx);
    assert!(harness.is_on_screen("compare-trouble", cx));
    assert!(harness.is_on_screen("got-it", cx));
    harness.click("follow-up", cx);
    assert!(!harness.is_on_screen("compare-trouble", cx));
}

#[gpui::test]
fn the_follow_up_asks_the_arm_and_selects_it(cx: &mut TestAppContext) {
    let harness = open_compare(cx);
    harness.click("follow-up", cx);
    assert_eq!(
        harness.takod.sent(method::ARM_PROMPT),
        [json!({"arm": "writer-1", "prompt": "Why a key?"})]
    );
    let picked = read_view(&harness, cx, |view, _| format!("{:?}", view.picked()));
    assert!(picked.contains("writer-1"), "{picked}");
}

#[gpui::test]
fn the_follow_up_is_off_when_the_arm_cant_answer(cx: &mut TestAppContext) {
    let harness = open_compare(cx);
    let writer = |state: &str, in_turn: bool| {
        let mut writer = listed_arm("writer-1", "claude-code", in_turn);
        writer["state"] = json!(state);
        writer
    };
    for writer in [
        writer("stopped", false),
        writer("attached", false),
        writer("running", true),
    ] {
        let mut arms = arms();
        arms[1] = writer;
        let info = super::plan::session_info(&sample_task("compare-open"), arms);
        harness
            .takod
            .notify_app(method::SESSION_CHANGED, Some(info));
        cx.run_until_parked();
        harness.click("follow-up", cx);
        assert_eq!(harness.takod.sent(method::ARM_PROMPT).len(), 0);
    }
}

#[gpui::test]
fn show_more_lists_every_file(cx: &mut TestAppContext) {
    let harness = open_task(&many_files(), arms(), cx);
    let before = height_of(&harness, "compare-result", cx);
    assert!(!harness.is_on_screen("compare-guess-more", cx));
    harness.click("compare-result-more", cx);
    assert!(!harness.is_on_screen("compare-result-more", cx));
    assert!(height_of(&harness, "compare-result", cx) > before);
}

#[gpui::test]
fn in_a_narrow_window_a_column_opens_the_diff_tab(cx: &mut TestAppContext) {
    let takod = takod_with(&sample_task("compare-open"), arms());
    takod.set_reply(method::WORKTREE_WATCH, changed(CLIENT));
    let harness = open(takod, cx);
    resize(&harness, 900., cx);
    assert!(harness.is_on_screen("compare-card", cx));
    harness.click("compare-guess", cx);
    assert!(!harness.is_on_screen("compare-card", cx));
    let key = Path::new(WORKTREE).join(CLIENT);
    let file = format!("file-{}", key.display());
    assert!(harness.is_on_screen(file.leak(), cx));
}
