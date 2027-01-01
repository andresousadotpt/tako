use std::sync::Arc;

use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::types::InvalidParamsData;
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::buttons::press;
use super::{Harness, session};
use crate::workspace::Selection;

const API: &str = "github.com/acme/api";
const WEB: &str = "github.com/acme/web";
const NOW: &str = "2026-12-18T12:02:00+00:00[UTC]";

fn run(id: &str, started: &str, outcome: Value) -> Value {
    json!({
        "id": id, "cause": {"by": "timer", "due": started, "late": null},
        "started": started, "command": "./backup.sh",
        "folder": "/Users/example", "outcome": outcome, "took_ms": 4000,
    })
}

fn passed(id: &str, started: &str) -> Value {
    run(id, started, json!({"state": "exited", "code": 0}))
}

fn failed(id: &str) -> Value {
    run(
        id,
        "2026-12-14T09:00:00Z",
        json!({"state": "exited", "code": 1}),
    )
}

fn running(id: &str) -> Value {
    let mut run = run(id, "2026-12-18T12:00:00Z", json!({"state": "running"}));
    run["took_ms"] = json!(null);
    run
}

fn schedule(repo: Option<&str>, name: &str, runs: Vec<Value>) -> Value {
    json!({
        "id": {"repo": repo, "name": name},
        "path": format!("/Users/example/.tako/schedules/{name}.yaml"),
        "content": {"fields": {
            "run": "scripts/check-backups.sh", "cron": "0 3 * * *", "when": "every day at 03:00",
        }},
        "folder": "/Users/example", "on": true, "next": "2026-12-19T03:00:00Z", "last_runs": runs,
    })
}

fn list(schedules: Vec<Value>) -> Value {
    json!({"schedules": schedules, "not_trusted": []})
}

fn backup_with(runs: Vec<Value>) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    set_runs(&takod, runs);
    takod
}

fn set_runs(takod: &FakeTakod, runs: Vec<Value>) {
    takod.set_reply(
        method::SCHEDULE_LIST,
        list(vec![schedule(None, "backup", runs.clone())]),
    );
    takod.set_reply(method::SCHEDULE_RUNS, json!({"runs": runs}));
}

fn set_log(takod: &FakeTakod, text: &str, earlier_lines: usize) {
    takod.set_reply(
        method::SCHEDULE_LOG,
        json!({"text": text, "earlier_lines": earlier_lines, "path": "/Users/example/one.log"}),
    );
}

fn a_failed_backup() -> Arc<FakeTakod> {
    let takod = backup_with(vec![failed("two"), passed("one", "2026-12-07T09:00:00Z")]);
    set_log(&takod, "$ ./backup.sh\nerror: no space left\nexit 1\n", 0);
    takod
}

fn open(takod: Arc<FakeTakod>, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod, true);
    let window = harness.window(cx);
    window
        .update(cx, |workspace, _, cx| {
            let page = workspace.schedules_page().clone();
            page.update(cx, |page, _| page.set_the_clock(NOW));
        })
        .unwrap();
    harness.click("page-schedules", cx);
    harness
}

fn last(harness: &Harness, method: &str) -> Value {
    harness.takod.sent(method).pop().unwrap()
}

fn changed(harness: &Harness, cx: &mut TestAppContext) {
    harness.takod.notify_app(method::SCHEDULE_CHANGED, None);
    cx.run_until_parked();
}

fn type_in(harness: &Harness, field: &'static str, text: &str, cx: &mut TestAppContext) {
    harness.click(field, cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn backup() -> Value {
    json!({"repo": null, "name": "backup"})
}

#[gpui::test]
fn a_click_opens_a_schedule_and_another_closes_it(cx: &mut TestAppContext) {
    let runs = vec![passed("one", "2026-12-18T03:00:00Z")];
    let takod = backup_with(runs);
    set_log(&takod, "$ ./backup.sh\n", 0);
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("dots-of-backup", cx));
    assert!(!harness.is_on_screen("run-now", cx));
    harness.click("open-backup", cx);
    assert!(harness.is_on_screen("run-now", cx));
    assert!(harness.is_on_screen("run-0", cx));
    assert!(!harness.is_on_screen("run-log", cx));
    harness.click("run-0", cx);
    assert!(harness.is_on_screen("run-log", cx));
    assert!(!harness.is_on_screen("failed-run", cx));
    harness.click("open-backup", cx);
    assert!(!harness.is_on_screen("runs", cx));
}

#[gpui::test]
fn a_failed_run_shows_its_output_and_asks_an_agent(cx: &mut TestAppContext) {
    let harness = open(a_failed_backup(), cx);
    harness.click("open-backup", cx);
    assert!(harness.is_on_screen("run-log", cx));
    assert!(harness.is_on_screen("failed-run", cx));
    harness.click("ask-an-agent", cx);
    let asked = last(&harness, method::ERROR_ASK);
    assert_eq!(
        asked["source"],
        json!({"kind": "schedule", "schedule": backup(), "run": "two"})
    );
    assert_eq!(asked["shown"]["message"], "no space left, exit 1");
}

#[gpui::test]
fn the_sidebar_says_what_failed_until_you_leave_the_run(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, a_failed_backup(), true);
    assert!(harness.is_on_screen("failed-schedules", cx));
    harness.click("page-schedules", cx);
    harness.click("open-backup", cx);
    assert_eq!(harness.calls_to(method::SCHEDULE_SAW_RUN), 0);
    assert!(harness.is_on_screen("failed-schedules", cx));
    harness.click("page-repos", cx);
    assert_eq!(
        last(&harness, method::SCHEDULE_SAW_RUN),
        json!({"schedule": backup(), "run": "two"})
    );
    let mut seen = failed("two");
    seen["seen"] = json!(true);
    set_runs(&harness.takod, vec![seen]);
    changed(&harness, cx);
    assert!(!harness.is_on_screen("failed-schedules", cx));
}

#[gpui::test]
fn a_script_that_never_started_shows_no_output(cx: &mut TestAppContext) {
    let why = json!({"state": "failed", "message": "no folder ~/repos/infra"});
    let harness = open(
        backup_with(vec![run("one", "2026-12-18T09:00:00Z", why)]),
        cx,
    );
    harness.click("open-backup", cx);
    assert!(harness.is_on_screen("failed-run", cx));
    assert!(!harness.is_on_screen("run-log", cx));
}

#[gpui::test]
fn run_now_shows_the_output_as_it_grows(cx: &mut TestAppContext) {
    let harness = open(a_failed_backup(), cx);
    harness.click("open-backup", cx);
    harness
        .takod
        .set_reply(method::SCHEDULE_RUN_NOW, json!({"run": "three"}));
    set_runs(&harness.takod, vec![running("three"), failed("two")]);
    set_log(&harness.takod, "$ ./backup.sh\n", 0);
    harness.click("run-now", cx);
    let params = json!({"schedule": backup(), "run": "three"});
    assert_eq!(last(&harness, method::SCHEDULE_LOG), params);
    assert!(harness.is_on_screen("stop-the-run", cx));
    assert!(!harness.is_on_screen("schedule-more", cx));
    assert!(!harness.is_on_screen("failed-run", cx));

    let reads = harness.calls_to(method::SCHEDULE_LOG);
    harness
        .takod
        .notify_app(method::SCHEDULE_OUTPUT, Some(params));
    let other = json!({"schedule": backup(), "run": "two"});
    harness
        .takod
        .notify_app(method::SCHEDULE_OUTPUT, Some(other));
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::SCHEDULE_LOG), reads + 1);

    harness.click("stop-the-run", cx);
    assert_eq!(
        last(&harness, method::SCHEDULE_STOP),
        json!({"schedule": backup()})
    );
}

#[gpui::test]
fn what_takod_refuses_shows_under_the_schedule(cx: &mut TestAppContext) {
    let harness = open(backup_with(vec![passed("one", "2026-12-18T03:00:00Z")]), cx);
    harness.click("open-backup", cx);
    harness.takod.fail_with(
        method::SCHEDULE_RUN_NOW,
        RpcError::invalid_request("backup still runs."),
    );
    harness.click("run-now", cx);
    assert!(harness.is_on_screen("schedule-trouble", cx));
}

#[gpui::test]
fn a_schedule_shows_its_last_runs_first(cx: &mut TestAppContext) {
    let runs = (0..12).map(|run| passed(&format!("run-{run}"), "2026-12-18T03:00:00Z"));
    let harness = open(backup_with(runs.collect()), cx);
    harness.click("open-backup", cx);
    assert!(harness.is_on_screen("run-6", cx));
    assert!(!harness.is_on_screen("run-7", cx));
    harness.click("show-all-runs", cx);
    assert!(harness.is_on_screen("run-11", cx));
    assert!(!harness.is_on_screen("show-all-runs", cx));
}

#[gpui::test]
fn a_schedule_with_no_runs_says_when_the_first_one_is(cx: &mut TestAppContext) {
    let harness = open(backup_with(Vec::new()), cx);
    harness.click("open-backup", cx);
    assert!(harness.is_on_screen("no-runs-yet", cx));
}

#[gpui::test]
fn a_long_log_links_to_its_file(cx: &mut TestAppContext) {
    let takod = backup_with(vec![failed("one")]);
    set_log(&takod, "line 900\nexit 1\n", 899);
    let harness = open(takod, cx);
    harness.click("open-backup", cx);
    assert!(harness.is_on_screen("open-the-log", cx));
}

#[gpui::test]
fn the_switch_turns_a_repo_schedule_on(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    let mut tests = schedule(Some(API), "nightly-tests", Vec::new());
    tests["on"] = json!(false);
    tests["next"] = json!(null);
    takod.set_reply(method::SCHEDULE_LIST, list(vec![tests]));
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("schedules-of-github.com/acme/api", cx));
    assert!(harness.is_on_screen("read-it-first", cx));
    harness.click("turn-github.com/acme/api/nightly-tests", cx);
    assert_eq!(
        last(&harness, method::SCHEDULE_SET_ON),
        json!({"schedule": {"repo": API, "name": "nightly-tests"}, "on": true})
    );
    assert!(!harness.is_on_screen("run-now", cx));
}

#[gpui::test]
fn review_opens_the_trust_question_in_a_session(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("one", "/Users/example/repos/web")]);
    takod.set_reply(
        method::SCHEDULE_LIST,
        json!({"schedules": [], "not_trusted": [
            {"repo": WEB, "folder": "/Users/example/repos/web", "count": 2},
        ]}),
    );
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("review-github.com/acme/web", cx));
    harness.click("review-the-repo", cx);
    assert!(matches!(harness.selection(cx), Selection::Session(_)));
}

#[gpui::test]
fn the_menu_turns_a_schedule_off_and_deletes_it(cx: &mut TestAppContext) {
    let harness = open(backup_with(Vec::new()), cx);
    harness.click("open-backup", cx);
    harness.click("schedule-more", cx);
    harness.click("turn-the-schedule", cx);
    assert_eq!(
        last(&harness, method::SCHEDULE_SET_ON),
        json!({"schedule": backup(), "on": false})
    );
    assert!(!harness.is_on_screen("schedule-menu", cx));

    harness.click("schedule-more", cx);
    harness.click("delete-the-schedule", cx);
    harness.click("keep-the-schedule", cx);
    assert_eq!(harness.calls_to(method::SCHEDULE_DELETE), 0);
    harness.click("schedule-more", cx);
    harness.click("delete-the-schedule", cx);
    harness.takod.set_reply(method::SCHEDULE_LIST, list(vec![]));
    harness.click("delete-for-good", cx);
    assert_eq!(
        last(&harness, method::SCHEDULE_DELETE),
        json!({"schedule": backup()})
    );
    assert!(harness.is_on_screen("no-schedules-yet", cx));
}

#[gpui::test]
fn the_menu_works_with_the_keyboard(cx: &mut TestAppContext) {
    let harness = open(backup_with(Vec::new()), cx);
    harness.click("open-backup", cx);
    harness.click("schedule-more", cx);
    press(&harness, "down down enter", cx);
    assert_eq!(harness.calls_to(method::SCHEDULE_SET_ON), 1);
    harness.click("schedule-more", cx);
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("schedule-menu", cx));
}

#[gpui::test]
fn a_new_schedule_goes_to_takod(cx: &mut TestAppContext) {
    let harness = open(FakeTakod::new(), cx);
    harness.click("new-schedule", cx);
    assert!(harness.is_on_screen("when-it-runs", cx));
    harness.click("create-the-schedule", cx);
    assert_eq!(harness.calls_to(method::SCHEDULE_ADD), 0);

    type_in(&harness, "name-of-a-schedule", "stale-branches", cx);
    type_in(&harness, "command-of-a-schedule", "./stale.sh", cx);
    harness.click("day-of-the-week", cx);
    harness.click("choice-Friday", cx);
    assert_eq!(
        last(&harness, method::SCHEDULE_READ_CRON),
        json!({"cron": "0 9 * * 5"})
    );
    type_in(&harness, "folder-of-a-schedule", "~/scripts", cx);
    harness.click("create-the-schedule", cx);
    assert_eq!(
        last(&harness, method::SCHEDULE_ADD),
        json!({
            "name": "stale-branches", "run": "./stale.sh", "cron": "0 9 * * 5",
            "place": {"kind": "you", "folder": "~/scripts"},
        })
    );
    assert!(!harness.is_on_screen("schedule-form", cx));
}

#[gpui::test]
fn a_new_schedule_can_go_in_a_repo(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [{"repo": API, "folders": ["/Users/example/repos/api", "/Users/example/api-fix"]}],
            "last_used": {"/Users/example/repos/api": 1, "/Users/example/api-fix": 9},
        }),
    );
    let harness = open(takod, cx);
    harness.click("new-schedule", cx);
    harness.click("every-hour", cx);
    assert!(!harness.is_on_screen("time-of-a-schedule", cx));
    type_in(&harness, "name-of-a-schedule", "tests", cx);
    type_in(&harness, "command-of-a-schedule", "make test", cx);
    harness.click("place-of-a-schedule", cx);
    harness.click("pick-api", cx);
    assert!(!harness.is_on_screen("folder-of-a-schedule", cx));
    harness.click("create-the-schedule", cx);
    assert_eq!(
        last(&harness, method::SCHEDULE_ADD)["place"],
        json!({"kind": "repo", "folder": "/Users/example/api-fix"})
    );
}

#[gpui::test]
fn a_cron_line_that_tako_cant_read_stops_the_new_schedule(cx: &mut TestAppContext) {
    let harness = open(FakeTakod::new(), cx);
    harness.click("new-schedule", cx);
    type_in(&harness, "name-of-a-schedule", "cleanup", cx);
    type_in(&harness, "command-of-a-schedule", "./cleanup.sh", cx);
    harness.click("own-cron-line", cx);
    harness.takod.set_reply(
        method::SCHEDULE_READ_CRON,
        json!({"wrong": {"message": "tako can't read \"8\". A day of the week is 0 to 7."}}),
    );
    type_in(&harness, "cron-of-a-schedule", "0 9 * * 8", cx);
    assert!(harness.is_on_screen("wrong-cron-line", cx));
    harness.click("create-the-schedule", cx);
    assert_eq!(harness.calls_to(method::SCHEDULE_ADD), 0);
}

#[gpui::test]
fn a_name_that_is_taken_keeps_what_you_typed(cx: &mut TestAppContext) {
    let harness = open(FakeTakod::new(), cx);
    harness.click("new-schedule", cx);
    type_in(&harness, "name-of-a-schedule", "Backup", cx);
    type_in(&harness, "command-of-a-schedule", "./backup.sh", cx);
    let data = InvalidParamsData {
        field: "name".to_string(),
    };
    harness.takod.fail_with(
        method::SCHEDULE_ADD,
        RpcError {
            data: serde_json::to_value(data).ok(),
            ..RpcError::new(code::INVALID_PARAMS, "A name has only lowercase letters.")
        },
    );
    harness.click("create-the-schedule", cx);
    assert!(harness.is_on_screen("cant-create-the-schedule", cx));
    type_in(&harness, "name-of-a-schedule", "s", cx);
    assert!(!harness.is_on_screen("cant-create-the-schedule", cx));
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("schedule-form", cx));
}

#[gpui::test]
fn a_file_with_an_error_asks_an_agent(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    let path = "/Users/example/.tako/schedules/stale.yaml";
    let mut stale = schedule(None, "stale", Vec::new());
    stale["content"] = json!({"error": {
        "path": path, "line": 3, "column": null,
        "message": "\"0 9 * *\" has 4 parts. A cron line has 5.",
    }});
    takod.set_reply(
        method::SCHEDULE_LIST,
        list(vec![stale, schedule(None, "backup", Vec::new())]),
    );
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("cant-read-a-schedule", cx));
    assert!(harness.is_on_screen("open-the-file", cx));
    assert!(harness.is_on_screen("schedule-backup", cx));
    harness.click("ask-about-the-file", cx);
    assert_eq!(
        last(&harness, method::ERROR_ASK)["source"],
        json!({"kind": "file", "path": path})
    );
}

#[gpui::test]
fn a_list_that_fails_can_be_read_again(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.fail_with(method::SCHEDULE_LIST, RpcError::internal("no answer"));
    let harness = open(takod, cx);
    assert!(harness.is_on_screen("cant-list-schedules", cx));
    harness.takod.set_reply(method::SCHEDULE_LIST, list(vec![]));
    harness.click("list-again", cx);
    assert!(harness.is_on_screen("no-schedules-yet", cx));
}

#[gpui::test]
fn a_narrow_window_puts_the_dots_under_run_now(cx: &mut TestAppContext) {
    let harness = open(a_failed_backup(), cx);
    harness.click("open-backup", cx);
    let window = harness.window(cx).into();
    let mut view = VisualTestContext::from_window(window, cx);
    let run_now = view.debug_bounds("run-now").unwrap();
    assert!(view.debug_bounds("dots-of-backup").unwrap().right() < run_now.left());
    view.simulate_resize(size(px(900.), px(780.)));
    cx.run_until_parked();
    let mut view = VisualTestContext::from_window(window, cx);
    let run_now = view.debug_bounds("run-now").unwrap();
    assert!(view.debug_bounds("dots-of-backup").unwrap().top() >= run_now.bottom());
    assert!(harness.fits_the_window("runs", cx));
}
