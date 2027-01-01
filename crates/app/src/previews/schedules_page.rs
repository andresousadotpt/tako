use super::*;
use crate::pages::Page;

const SCHEDULES: &str = "delegate-to-a-bot/22-schedules.png";
const STATES: &str = "delegate-to-a-bot/273-schedules-states.png";
const NOW: &str = "2026-12-18T12:02:00+00:00[UTC]";
const SYNC: &str = "github.com/acme/sync-service";
const NARROW: (f32, f32) = (900., 780.);
const FAILED_LOG: &str = "$ ts-node scripts/stale-branches.ts\nfetching 4 repos…\n\
    error: infra: remote rejected (auth)\nexit 1\n";

struct Look {
    name: &'static str,
    mockup: &'static str,
    size: (f32, f32),
    list: Option<Value>,
    runs: Vec<Value>,
    log: &'static str,
    does: &'static [&'static str],
    wrong_cron: bool,
}

fn run(started: &str, outcome: Value, seconds: u64) -> Value {
    json!({
        "id": started, "cause": {"by": "timer", "due": started, "late": null},
        "started": started, "command": "ts-node scripts/stale-branches.ts",
        "folder": "/Users/example/work/sync-service", "outcome": outcome,
        "took_ms": seconds * 1000,
    })
}

fn passed(started: &str, seconds: u64) -> Value {
    run(started, json!({"state": "exited", "code": 0}), seconds)
}

fn still_runs(started: &str, cause: Value) -> Value {
    let mut run = run(started, json!({"state": "running"}), 0);
    run["took_ms"] = json!(null);
    run["cause"] = cause;
    run
}

fn all_passed(runs: usize) -> Vec<Value> {
    (0..runs)
        .map(|run| passed(&format!("2026-12-1{run}T03:00:00Z"), 5))
        .rev()
        .collect()
}

fn mondays() -> Vec<Value> {
    vec![
        passed("2026-12-07T09:00:00Z", 11),
        passed("2026-11-30T09:00:00Z", 9),
        passed("2026-11-23T09:00:00Z", 10),
        passed("2026-11-16T09:00:00Z", 9),
    ]
}

fn a_failed_monday() -> Vec<Value> {
    let failed = json!({"state": "exited", "code": 1});
    let mut runs = vec![run("2026-12-14T09:00:00Z", failed, 4)];
    runs.extend(mondays());
    runs
}

fn schedule(repo: Option<&str>, name: &str, says: [&str; 4], runs: &[Value]) -> Value {
    let [command, cron, when, next] = says;
    json!({
        "id": {"repo": repo, "name": name},
        "path": format!("/Users/example/.tako/schedules/{name}.yaml"),
        "content": {"fields": {"run": command, "cron": cron, "when": when}},
        "folder": "/Users/example/work", "on": true, "next": next, "last_runs": runs,
    })
}

fn backups(runs: &[Value]) -> Value {
    let says = [
        "scripts/check-backups.sh",
        "0 3 * * *",
        "every day at 03:00",
        "2026-12-19T03:00:00Z",
    ];
    schedule(None, "nightly-backup-check", says, runs)
}

fn stale_branches(repo: Option<&str>, runs: &[Value]) -> Value {
    let says = [
        "ts-node scripts/stale-branches.ts",
        "0 9 * * 1",
        "Mondays at 09:00",
        "2026-12-21T09:00:00Z",
    ];
    schedule(repo, "weekly-stale-branches", says, runs)
}

fn rotate_logs(runs: &[Value]) -> Value {
    let says = [
        "scripts/rotate-logs.sh",
        "0 */6 * * *",
        "every 6 hours",
        "2026-12-18T18:00:00Z",
    ];
    schedule(None, "rotate-staging-logs", says, runs)
}

fn list(schedules: Vec<Value>) -> Option<Value> {
    Some(json!({"schedules": schedules, "not_trusted": []}))
}

fn three(failed: &[Value]) -> Option<Value> {
    let others = all_passed(7);
    list(vec![
        backups(&others),
        stale_branches(None, failed),
        rotate_logs(&others),
    ])
}

fn from_repos() -> Option<Value> {
    let says = [
        "pnpm test sync",
        "0 3 * * *",
        "every day at 03:00",
        "2026-12-19T03:00:00Z",
    ];
    let mut tests = schedule(Some(SYNC), "nightly-sync-tests", says, &[]);
    tests["on"] = json!(false);
    tests["next"] = json!(null);
    Some(json!({
        "schedules": [
            backups(&all_passed(7)), tests, stale_branches(Some(SYNC), &all_passed(5)),
        ],
        "not_trusted": [
            {"repo": "github.com/acme/web", "folder": sample_folder("web"), "count": 2},
        ],
    }))
}

fn a_broken_file() -> Option<Value> {
    let mut broken = stale_branches(None, &[]);
    broken["content"] = json!({"error": {
        "path": "/Users/example/.tako/schedules/stale-branches.yaml", "line": 3, "column": null,
        "message": "\"0 9 * *\" has 4 parts. A cron line has 5.",
    }});
    list(vec![broken, backups(&all_passed(7))])
}

fn late_runs() -> Vec<Value> {
    let mut late = passed("2026-12-18T08:14:00Z", 6);
    late["cause"] = json!({"by": "timer", "due": "2026-12-18T03:00:00Z", "late": "asleep"});
    vec![
        late,
        passed("2026-12-17T03:00:00Z", 5),
        passed("2026-12-16T03:00:00Z", 6),
    ]
}

fn skipped_runs() -> Vec<Value> {
    let (noon, six) = ("2026-12-18T12:00:00Z", "2026-12-18T06:00:00Z");
    vec![
        run(noon, json!({"state": "skipped", "still_runs": six}), 0),
        still_runs(six, json!({"by": "timer", "due": six, "late": null})),
        passed("2026-12-18T00:00:00Z", 41),
    ]
}

fn no_folder_runs() -> Vec<Value> {
    let why = json!({"state": "failed", "message": "no folder ~/repos/infra"});
    vec![run("2026-12-18T09:00:00Z", why, 0)]
}

fn started_by_you() -> Vec<Value> {
    let mut runs = vec![still_runs("2026-12-18T12:01:56Z", json!({"by": "you"}))];
    runs.extend(mondays());
    runs
}

fn sync_service() -> Value {
    let folder = sample_folder("sync-service");
    json!({
        "repos": [{"repo": SYNC, "folders": [folder]}],
        "last_used": {(folder.display().to_string()): 4},
    })
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut cx = headless_app();
    let takod = sample_takod();
    takod.set_settings_file(appearance_setting(mode));
    takod.set_reply(method::REPO_LIST, sync_service());
    match &look.list {
        Some(list) => takod.set_reply(method::SCHEDULE_LIST, list.clone()),
        None => {
            let error = tako_protocol::RpcError::internal("takod gave no answer.");
            takod.fail_with(method::SCHEDULE_LIST, error);
        }
    }
    takod.set_reply(method::SCHEDULE_RUNS, json!({"runs": look.runs}));
    takod.set_reply(
        method::SCHEDULE_LOG,
        json!({"text": look.log, "earlier_lines": 0, "path": "/Users/example/one.log"}),
    );
    if look.wrong_cron {
        takod.set_reply(
            method::SCHEDULE_READ_CRON,
            json!({"wrong": {"message": "tako can't read \"8\". A day of the week is 0 to 7."}}),
        );
    }
    let connector = Arc::new(FakeConnector::new(takod, true));
    let window = open_workspace_of(look.size.0, look.size.1, connector, &mut cx);
    change_workspace(window, &mut cx, |workspace, _, cx| {
        let page = workspace.schedules_page().clone();
        page.update(cx, |page, _| page.set_the_clock(NOW));
        workspace.select(Selection::Page(Page::Schedules), cx);
    });
    for does in look.does {
        change_workspace(window, &mut cx, |workspace, window, cx| {
            let page = workspace.schedules_page().clone();
            page.update(cx, |page, cx| page.do_in_a_preview(does, window, cx));
        });
    }
    picture_of(&mut cx, window.into())
}

fn preview(look: &Look) {
    let light = render_look(ThemeMode::Light, look);
    let dark = render_look(ThemeMode::Dark, look);
    write_pictures(look.name, look.mockup, &light, &dark, &output_folder());
}

fn look(name: &'static str, list: Option<Value>) -> Look {
    Look {
        name,
        mockup: STATES,
        size: (SCREEN_WIDTH, SCREEN_HEIGHT),
        list,
        runs: Vec::new(),
        log: FAILED_LOG,
        does: &[],
        wrong_cron: false,
    }
}

fn first_opened(name: &'static str, shown: fn(&[Value]) -> Value, runs: Vec<Value>) -> Look {
    Look {
        list: list(vec![shown(&runs)]),
        runs,
        does: &["open the first"],
        ..look(name, None)
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn schedules_page_screens() {
    let failed = || Look {
        mockup: SCHEDULES,
        runs: a_failed_monday(),
        does: &["open the second"],
        ..look("22-schedules", three(&a_failed_monday()))
    };
    preview(&failed());
    preview(&Look {
        name: "273-schedules-narrow",
        mockup: STATES,
        size: NARROW,
        ..failed()
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn schedules_page_runs() {
    let yours = |runs: &[Value]| stale_branches(None, runs);
    preview(&first_opened("273-schedules-late", backups, late_runs()));
    preview(&first_opened(
        "273-schedules-skipped",
        rotate_logs,
        skipped_runs(),
    ));
    preview(&Look {
        log: "$ ts-node scripts/stale-branches.ts\nfetching 4 repos…\n",
        ..first_opened("273-schedules-run-now", yours, started_by_you())
    });
    preview(&first_opened("273-schedules-no-runs", yours, Vec::new()));
    preview(&Look {
        log: "",
        ..first_opened("273-schedules-no-folder", yours, no_folder_runs())
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn schedules_page_repos_and_trouble() {
    preview(&look("273-schedules-from-a-repo", from_repos()));
    preview(&look("273-schedules-broken-file", a_broken_file()));
    preview(&look("273-schedules-none-yet", list(Vec::new())));
    preview(&look("273-schedules-cant-list", None));
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn schedules_page_form_and_menu() {
    let does = |name, does| Look {
        does,
        ..look(name, three(&mondays()))
    };
    preview(&does("273-schedules-new", &["new weekly one"]));
    preview(&does("273-schedules-new-empty", &["new schedule"]));
    preview(&Look {
        wrong_cron: true,
        ..does(
            "273-schedules-wrong-cron",
            &["new one with a wrong cron line"],
        )
    });
    preview(&does("273-schedules-menu", &["open the menu"]));
    preview(&Look {
        list: list(vec![stale_branches(Some(SYNC), &mondays())]),
        ..does("273-schedules-delete", &["delete the first"])
    });
}
