use super::*;

const PAGE: &str = "delegate-to-a-bot/275-bots-runs-and-memory.png";

fn pull_request(number: u64, what: &str) -> Value {
    json!({"pull_requests": {"changes": [{
        "url": format!("https://github.com/acme/sync-service/pull/{number}"),
        "title": "Retry uploads", "number": number, "head": null, "what": [what],
    }]}})
}

fn one_run(state: &str, started: &str, ended: &str, changes: Value) -> Value {
    with(with(run(state, started), json!({"ended": ended})), changes)
}

fn work(changes: Value) -> Value {
    with(
        json!({
            "folder": sample_folder("sync-service"), "branch": "tako/pr-watcher/2026-12-18-0902",
            "commit": null, "changes": null, "pull_request": null, "pull_request_ended": null,
        }),
        changes,
    )
}

fn runs() -> Vec<Value> {
    let newest = json!({
        "started_by": pull_request(431, "It has new commits. The newest is 9f2c4e1."),
        "report": "Fixed the flaky upload test. It raced with the timer.",
        "work": work(json!({"changes": {"commits": 1, "files": 3}})),
        "refusals": [
            {"what": "npm publish --dry-run", "allowed_by": ["run(npm publish --dry-run)"]},
            {"what": "edit .github/workflows/ci.yml", "allowed_by": []},
        ],
    });
    let failed = json!({
        "started_by": pull_request(428, "A check failed: lint."),
        "why": "The repo has changes that tako can't move.",
    });
    let merged = json!({
        "started_by": pull_request(425, "It's open now."),
        "report": "Fixed it.",
        "work": work(json!({
            "pull_request": "https://github.com/acme/sync-service/pull/426",
            "pull_request_ended": "merged",
        })),
    });
    let mut runs = vec![
        one_run(
            "done",
            "2026-12-18T09:02:00Z",
            "2026-12-18T09:14:00Z",
            newest,
        ),
        one_run(
            "failed",
            "2026-12-17T17:40:00Z",
            "2026-12-17T17:40:41Z",
            failed,
        ),
        one_run(
            "stopped",
            "2026-12-17T11:15:00Z",
            "2026-12-17T11:18:00Z",
            json!({}),
        ),
        one_run(
            "done",
            "2026-12-14T09:02:00Z",
            "2026-12-14T09:24:00Z",
            merged,
        ),
    ];
    let older = (1..=6).rev().map(|day| {
        let (started, ended) = (
            format!("2026-12-{day:02}T09:00:00Z"),
            format!("2026-12-{day:02}T09:08:00Z"),
        );
        one_run("done", &started, &ended, json!({"report": "All is green."}))
    });
    runs.extend(older);
    runs
}

fn tab(name: &'static str, runs: Vec<Value>, does: &'static [&'static str]) -> Look {
    let newest = runs.first().cloned().unwrap_or_default();
    Look {
        mockup: PAGE,
        runs,
        thread: Some(chat::thread()),
        does,
        ..look(name, one(watcher(newest)))
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn bots_page_runs() {
    preview(&tab("275-bots-runs", runs(), &["show the runs"]));
    let working = with(
        run("working", "2026-12-18T09:02:00Z"),
        json!({"started_by": "you"}),
    );
    preview(&tab(
        "275-bots-runs-working",
        vec![working],
        &["show the runs"],
    ));
    preview(&tab("275-bots-no-runs", Vec::new(), &["show the runs"]));
    let old = &["show the runs", "open an old run"];
    preview(&tab("275-bots-old-run", runs(), old));
}
