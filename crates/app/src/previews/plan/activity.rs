use tako_testkit::{LoopMoment, sample_loop};

use super::*;

const MOCKUP: &str = "ship-a-feature/237-activity.png";
const NARROW: f32 = 900.;
const TITLE: Act = Act::Click(1_000., 790.);

fn row(turn: u32, minute: u32, arm: &str, repos: &[&str], state: Value) -> Value {
    let names = arm.split('-').next().unwrap_or(arm);
    let name = format!("{}{}", names[..1].to_uppercase(), &names[1..]);
    let repos: Vec<_> = repos.iter().copied().filter_map(repo).collect();
    json!({
        "turn": turn, "at": format!("2026-12-28T12:{minute:02}:00Z"), "arm": arm,
        "arm_file": null, "name": name, "repos": repos, "actions": 4, "state": state,
    })
}

fn works(does: &str) -> Value {
    json!({"is": "works", "does": does})
}

fn says(how: &str, says: &str) -> Value {
    json!({"is": "ended", "how": how, "files_read": 0, "changed": null, "says": says})
}

fn read(files: u32) -> Value {
    json!({"is": "ended", "how": "done", "files_read": files, "changed": null, "says": null})
}

fn changed(how: &str, added: u32, removed: u32, only_file: Option<&str>) -> Value {
    let files = if only_file.is_some() { 1 } else { 2 };
    let lines = json!({"files": files, "only_file": only_file, "added": added, "removed": removed});
    json!({"is": "ended", "how": how, "files_read": 0, "changed": lines, "says": null})
}

fn working_rows() -> Vec<Value> {
    vec![
        row(1, 4, "reader-1", &[SYNC, WEB], read(19)),
        row(
            2,
            5,
            "writer-1",
            &[SYNC],
            works("editing src/sync/client.ts"),
        ),
        row(3, 5, "tester-1", &[SYNC], works("Run pnpm test sync")),
    ]
}

fn asks_to_run_the_tests() -> Value {
    json!({"permissions": [{
        "permission": "p-1", "session": PLAN_SESSION, "arm": "tester-1",
        "tool_call": {
            "toolCallId": "call-1", "kind": "execute", "title": "pnpm test sync",
            "rawInput": {"command": "pnpm test sync"},
        },
        "options": [
            {"optionId": "allow", "name": "Allow", "kind": "allow_once"},
            {"optionId": "reject", "name": "Reject", "kind": "reject_once"},
        ],
        "suggested": [],
        "repo_folder": null,
    }]})
}

fn arms(paused_writer: bool) -> Value {
    let mut writer = sample_arm("writer-1", "claude-code", true);
    if paused_writer {
        writer["paused"] = json!({"agent": "claude-code", "until": "2026-12-28T14:00:00Z"});
    }
    let mut skeptic = sample_arm("skeptic-1", "claude-code", false);
    skeptic["waits_for"] = json!("tester-1");
    json!([
        writer,
        sample_arm("reader-1", "claude-code", false),
        sample_arm("tester-1", "claude-code", true),
        skeptic,
    ])
}

fn scene(activity: Vec<Value>) -> Scene {
    Scene {
        arms: json!([
            sample_arm("writer-1", "claude-code", true),
            sample_arm("tester-1", "claude-code", false),
        ]),
        activity,
        ..Scene::of(with_repos_of_acme(sample_loop(LoopMoment::Running)))
    }
}

fn while_arms_work() -> Scene {
    Scene {
        arms: arms(false),
        prompts: Some(asks_to_run_the_tests()),
        ..scene(working_rows())
    }
}

fn when_they_are_done() -> Scene {
    scene(vec![
        row(
            1,
            8,
            "writer-1",
            &[SYNC],
            changed("done", 9, 2, Some("src/sync/client.ts")),
        ),
        row(
            2,
            14,
            "writer-2",
            &[WEB],
            changed("done", 4, 1, Some("src/SyncBanner.tsx")),
        ),
        row(
            3,
            16,
            "tester-1",
            &[SYNC, WEB],
            says("done", "All 14 tests pass."),
        ),
        row(
            4,
            18,
            "skeptic-1",
            &[SYNC, WEB],
            says("done", "Found no problem."),
        ),
    ])
}

fn ends_another_way() -> Scene {
    let stopped = changed("stopped", 3, 0, Some("src/sync/client.ts"));
    let rows = vec![
        row(1, 9, "tester-1", &[SYNC], says("failed", "The agent quit.")),
        row(2, 10, "writer-1", &[SYNC], stopped),
        row(3, 11, "writer-1", &[SYNC], works("Edit client.ts")),
    ];
    Scene {
        arms: arms(true),
        ..scene(rows)
    }
}

fn a_long_list() -> Scene {
    let done = |text| says("done", text);
    let mut rows = working_rows();
    rows.truncate(1);
    rows.extend([
        row(
            2,
            8,
            "writer-1",
            &[SYNC],
            changed("done", 9, 2, Some("src/sync/client.ts")),
        ),
        row(3, 16, "tester-1", &[SYNC], done("All 14 tests pass.")),
        row(4, 18, "reviewer-1", &[SYNC], done("The retry has a limit.")),
        row(5, 21, "writer-1", &[API], changed("done", 12, 3, None)),
        row(6, 24, "tester-1", &[API], done("2 of 31 tests fail.")),
        row(7, 25, "writer-1", &[API], works("editing routes/sync.ts")),
    ]);
    scene(rows)
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn activity_screens() {
    let narrow = Scene {
        window: (NARROW, SCREEN_HEIGHT),
        tab_next_to_terminals: Some(Tab::Story),
        ..while_arms_work()
    };
    for (name, scene) in [
        ("237-working", while_arms_work()),
        ("237-done", when_they_are_done()),
        ("237-ends-another-way", ends_another_way()),
        ("237-long", a_long_list()),
        ("237-folded", while_arms_work().with(&[TITLE])),
        ("237-narrow", narrow),
    ] {
        preview_next_to(name, MOCKUP, &scene);
    }
}
