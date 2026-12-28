use gpui::{Entity, TestAppContext};
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::method;
use tako_testkit::FakeTakod;

use super::side_pane::narrow::resize;
use super::{API_FOLDER, Harness, api_session, listed_arm, ready_agent, session};
use crate::session_view::{SessionView, Target};
use crate::side_pane::Tab;

const REPO: &str = "github.com/acme/api";

fn row(turn: u32, arm: &str, state: Value) -> Value {
    json!({
        "turn": turn, "at": "2026-12-28T12:04:00Z", "arm": arm, "arm_file": null, "name": arm,
        "repos": [REPO], "actions": 2, "state": state,
    })
}

fn done(says: &str) -> Value {
    json!({"is": "ended", "how": "done", "files_read": 0, "changed": null, "says": says})
}

fn works() -> Value {
    json!({"is": "works", "does": "editing client.ts"})
}

fn two_arms() -> Vec<Value> {
    vec![
        listed_arm("writer-1", "claude-code", true),
        listed_arm("tester-1", "claude-code", false),
    ]
}

fn open(rows: Vec<Value>, cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER)]);
    takod.set_reply(method::SESSION_GET, api_session(two_arms()));
    takod.set_reply(method::ACTIVITY_LIST, json!({"rows": rows}));
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-api", cx);
    resize(&harness, 1_440., cx);
    harness
}

fn changes(harness: &Harness, row: Value, cx: &mut TestAppContext) {
    let params = json!({"session": "api", "row": row});
    let method = method::ACTIVITY_CHANGED;
    harness.takod.notify_app(method, Some(params));
    cx.run_until_parked();
}

fn view(harness: &Harness, cx: &mut TestAppContext) -> Entity<SessionView> {
    let window = harness.window(cx);
    let view = window.read_with(cx, |workspace, _| workspace.session_view().clone());
    view.expect("the window is closed")
}

fn pick(harness: &Harness, tab: Tab, cx: &mut TestAppContext) {
    let view = view(harness, cx);
    let pane = cx.read(|cx| view.read(cx).side_pane().clone());
    pane.update(cx, |pane, cx| pane.pick(tab, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn no_list_and_no_count_before_the_first_turn(cx: &mut TestAppContext) {
    let harness = open(Vec::new(), cx);
    assert!(!harness.is_on_screen("activity", cx));
    assert!(!harness.is_on_screen("actions-count", cx));
    changes(&harness, row(1, "writer-1", works()), cx);
    assert!(harness.is_on_screen("activity-row-0", cx));
    assert!(harness.is_on_screen("actions-count", cx));
}

#[gpui::test]
fn a_turn_keeps_its_row_when_it_ends(cx: &mut TestAppContext) {
    let harness = open(vec![row(1, "writer-1", works())], cx);
    changes(&harness, row(1, "writer-1", done("Added a retry.")), cx);
    assert!(harness.is_on_screen("activity-row-0", cx));
    assert!(!harness.is_on_screen("activity-row-1", cx));
    changes(&harness, row(2, "tester-1", works()), cx);
    assert!(harness.is_on_screen("activity-row-1", cx));
}

#[gpui::test]
fn five_rows_show_with_the_newest_last(cx: &mut TestAppContext) {
    let rows = (1..=8).map(|turn| row(turn, "writer-1", done("Done.")));
    let harness = open(rows.collect(), cx);
    assert!(harness.is_on_screen("activity-row-7", cx));
    assert!(!harness.is_on_screen("activity-row-0", cx));
}

#[gpui::test]
fn a_click_on_the_title_folds_the_list(cx: &mut TestAppContext) {
    let harness = open(vec![row(1, "writer-1", works())], cx);
    harness.click("activity-title", cx);
    assert!(!harness.is_on_screen("activity-row-0", cx));
    assert!(harness.is_on_screen("activity-folded-line", cx));
    harness.click("activity-title", cx);
    assert!(harness.is_on_screen("activity-row-0", cx));
}

#[gpui::test]
fn the_count_shows_the_diff_tab_with_the_list_open(cx: &mut TestAppContext) {
    let harness = open(vec![row(1, "writer-1", works())], cx);
    harness.click("activity-title", cx);
    pick(&harness, Tab::Files, cx);
    assert!(!harness.is_on_screen("activity", cx));
    harness.click("actions-count", cx);
    assert!(harness.is_on_screen("activity-row-0", cx));
}

#[gpui::test]
fn a_narrow_window_starts_folded_with_no_room_for_the_count(cx: &mut TestAppContext) {
    let harness = open(vec![row(1, "writer-1", works())], cx);
    resize(&harness, 900., cx);
    pick(&harness, Tab::Story, cx);
    assert!(harness.is_on_screen("activity-folded-line", cx));
    assert!(!harness.is_on_screen("activity-row-0", cx));
}

#[gpui::test]
fn a_click_on_a_row_shows_that_arms_thread(cx: &mut TestAppContext) {
    let rows = vec![
        row(1, "tester-1", done("All 14 tests pass.")),
        row(2, "writer-1", works()),
    ];
    let harness = open(rows, cx);
    harness.click("activity-row-0", cx);
    let view = view(&harness, cx);
    let picked = cx.read(|cx| view.read(cx).picked().cloned());
    let tester = ArmId("tester-1".to_string());
    assert_eq!(picked, Some(Target::Arm(tester)));
}

#[gpui::test]
fn rows_go_by_the_time_they_show(cx: &mut TestAppContext) {
    let mut ended_last = row(1, "writer-1", done("Added a retry."));
    ended_last["at"] = json!("2026-12-28T12:09:00Z");
    let rows = vec![ended_last, row(2, "tester-1", done("Tests pass."))];
    let harness = open(rows, cx);
    let view = view(&harness, cx);
    let arms: Vec<String> = cx.read(|cx| {
        let live = view.read(cx).live(cx).expect("the session is live");
        live.activity().map(|row| row.arm.0.clone()).collect()
    });
    assert_eq!(arms, ["tester-1", "writer-1"]);
}
