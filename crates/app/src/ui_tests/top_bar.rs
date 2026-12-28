use gpui::{Bounds, Pixels, TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::method;
use tako_testkit::{FakeTakod, sample_task};

use super::side_pane::narrow::resize;
use super::{Harness, listed_arm, ready_agent, session};
use crate::session_header::folders::BarFolder;
use crate::session_header::widths::{BarContent, widths};

const NAMES: [&str; 8] = [
    "sync", "web", "api", "infra", "docs", "mobile", "billing", "auth",
];
const BRANCH: &str = "tako/retry";
const RIGHT_SIDE: f32 = 16.;

fn folder(name: &str) -> String {
    format!("/Users/example/repos/{name}")
}

fn session_with(folders: usize, arms: &[Value], task: Option<&str>) -> Value {
    let folders: Vec<String> = NAMES
        .iter()
        .take(folders)
        .map(|name| folder(name))
        .collect();
    json!({
        "session": "retry",
        "folders": folders,
        "repos": [],
        "mode": "accept_edits",
        "model": null,
        "arms": arms,
        "task": task.map(sample_task),
    })
}

fn open(folders: usize, arms: &[Value], task: Option<&str>, cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("retry", &folder("sync"))]);
    takod.set_reply(method::SESSION_GET, session_with(folders, arms, task));
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code")]}),
    );
    takod.set_reply(method::REPO_BRANCH, json!({"branch": BRANCH}));
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-retry", cx);
    harness
}

fn working() -> Value {
    let mut arm = listed_arm("writer-1", "claude-code", true);
    arm["usage"] = json!({"context": null, "tokens": 412_000});
    arm
}

fn idle() -> Value {
    listed_arm("reader-1", "claude-code", false)
}

fn place_of(
    harness: &Harness,
    selector: &'static str,
    cx: &mut TestAppContext,
) -> Option<Bounds<Pixels>> {
    let window = harness.window(cx).into();
    VisualTestContext::from_window(window, cx).debug_bounds(selector)
}

fn width_of(harness: &Harness, selector: &'static str, cx: &mut TestAppContext) -> f32 {
    place_of(harness, selector, cx).map_or(0., |place| place.size.width.into())
}

fn assert_that_the_bar_fits(harness: &Harness, width: f32, cx: &mut TestAppContext) {
    let order = [
        "session-title",
        "folder-sync",
        "folder-web",
        "folder-auth",
        "more-folders",
        "add-folder",
        "mode-picker",
        "stop-all",
        "tokens-used",
        "open-in-terminal",
        "go-in-the-top-bar",
    ];
    let places: Vec<_> = order
        .into_iter()
        .filter_map(|selector| place_of(harness, selector, cx).map(|place| (selector, place)))
        .collect();
    for pair in places.windows(2) {
        let [(left, left_place), (right, right_place)] = pair else {
            continue;
        };
        assert!(
            left_place.right() <= right_place.left(),
            "{left} is over {right} at {width}"
        );
    }
    let (last, place) = places.last().expect("the bar is empty");
    let right = f32::from(place.right());
    assert!((right - (width - RIGHT_SIDE)).abs() < 1., "{last}: {right}");
}

#[gpui::test]
fn the_bar_fits_at_every_width(cx: &mut TestAppContext) {
    for folders in [1, 2, 3, 8] {
        for arms in [vec![], vec![working()]] {
            for task in [None, Some("plan-waiting")] {
                let harness = open(folders, &arms, task, cx);
                for width in [900., 1_000., 1_179., 1_180., 1_440., 2_000.] {
                    resize(&harness, width, cx);
                    assert_that_the_bar_fits(&harness, width, cx);
                    assert!(harness.is_on_screen("folder-sync", cx));
                    let has_go = harness.is_on_screen("go-in-the-top-bar", cx);
                    assert_eq!(has_go, task.is_some(), "{width}");
                    let has_stop_all = harness.is_on_screen("stop-all", cx);
                    assert_eq!(has_stop_all, !arms.is_empty(), "{width}");
                }
            }
        }
    }
}

#[gpui::test]
fn the_widths_that_tako_computes_are_the_drawn_ones(cx: &mut TestAppContext) {
    let harness = open(2, &[working()], Some("plan-waiting"), cx);
    let computed = |harness: &Harness, cx: &mut TestAppContext| {
        let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
        window.update(|window, cx| {
            let folders = NAMES.iter().take(2).map(|name| BarFolder {
                path: folder(name).into(),
                branch: Some(BRANCH.to_string()),
            });
            let folders: Vec<_> = folders.collect();
            let content = BarContent {
                room: 0.,
                title: "retry",
                folders: &folders,
                mode: "Accept edits",
                tokens: Some("412k tokens used"),
                has_stop_all: true,
                has_go: true,
                push: None,
            };
            widths(&content, window, cx)
        })
    };
    resize(&harness, 2_000., cx);
    let widths = computed(&harness, cx);
    for (selector, width) in [
        ("folder-sync", widths.folders[0].with_branch),
        ("add-folder", widths.add_folder),
        ("mode-picker", widths.mode.with_prefix),
        ("stop-all", widths.stop_all.unwrap()),
        ("tokens-used", widths.tokens.unwrap()),
        ("open-in-terminal", widths.terminal.with_keys),
        ("go-in-the-top-bar", widths.go.unwrap()),
    ] {
        let drawn = width_of(&harness, selector, cx);
        assert!((drawn - width).abs() <= 1., "{selector}: {drawn} {width}");
    }
    resize(&harness, 900., cx);
    let drawn = width_of(&harness, "mode-picker", cx);
    assert!((drawn - widths.mode.short).abs() <= 1.);
    assert_eq!(
        width_of(&harness, "folder-sync", cx),
        widths.folders[0].badge
    );
}

#[gpui::test]
fn stop_all_shows_only_while_an_arm_works(cx: &mut TestAppContext) {
    let harness = open(1, &[idle()], None, cx);
    assert!(!harness.is_on_screen("stop-all", cx));
    harness.takod.notify_app(
        method::SESSION_CHANGED,
        Some(session_with(1, &[idle(), working()], None)),
    );
    cx.run_until_parked();
    assert!(harness.is_on_screen("stop-all", cx));
}

#[gpui::test]
fn the_question_closes_when_the_last_turn_ends(cx: &mut TestAppContext) {
    let harness = open(1, &[working()], None, cx);
    harness.click("stop-all", cx);
    assert!(harness.is_on_screen("stop-all-question", cx));
    for arms in [[idle()], [working()]] {
        harness
            .takod
            .notify_app(method::SESSION_CHANGED, Some(session_with(1, &arms, None)));
        cx.run_until_parked();
        assert!(!harness.is_on_screen("stop-all-question", cx));
    }
}

#[gpui::test]
fn the_folders_that_dont_fit_are_in_a_list(cx: &mut TestAppContext) {
    let harness = open(8, &[], Some("plan-waiting"), cx);
    resize(&harness, 900., cx);
    assert!(!harness.is_on_screen("folder-auth", cx));
    harness.click("more-folders", cx);
    assert!(harness.is_on_screen("folders-that-dont-fit", cx));
    assert!(!harness.is_on_screen("hidden-folder-sync", cx));
    harness.click("hidden-folder-auth", cx);
    assert!(harness.is_on_screen("folders-that-dont-fit", cx));
    harness.click("plan-card", cx);
    assert!(!harness.is_on_screen("folders-that-dont-fit", cx));
}

fn reads_of(harness: &Harness, name: &str) -> usize {
    let read = json!({"path": folder(name)});
    let sent = harness.takod.sent(method::REPO_BRANCH);
    sent.iter().filter(|params| **params == read).count()
}

#[gpui::test]
fn the_bar_reads_the_branch_of_each_folder_once(cx: &mut TestAppContext) {
    let harness = open(2, &[], None, cx);
    resize(&harness, 1_440., cx);
    assert_eq!(reads_of(&harness, "web"), 1);
    let with_a_branch = width_of(&harness, "folder-web", cx);
    harness
        .takod
        .set_reply(method::REPO_BRANCH, json!({"branch": null}));
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(session_with(3, &[], None)));
    cx.run_until_parked();
    assert_eq!(reads_of(&harness, "web"), 1);
    assert_eq!(reads_of(&harness, "api"), 1);
    assert_eq!(width_of(&harness, "folder-web", cx), with_a_branch);
    assert!(width_of(&harness, "folder-api", cx) < with_a_branch);
}

fn arm_on(name: &str, branch: Option<&str>) -> Value {
    json!({
        "arm": name,
        "agent": "claude-code",
        "repo": "github.com/acme/sync",
        "worktree": branch.map(|_| format!("/Users/example/.tako/worktrees/{name}")),
        "branch": branch,
        "state": "running",
        "in_turn": false,
    })
}

fn shown_branches(harness: &Harness, cx: &mut TestAppContext) -> Vec<Option<String>> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            view.branches_in_the_bar(cx)
        })
        .unwrap()
}

#[gpui::test]
fn a_folder_shows_the_branch_of_the_arm_you_see(cx: &mut TestAppContext) {
    let arms = [
        arm_on("reader", None),
        arm_on("writer-1", Some("tako/first")),
        arm_on("writer-2", Some("tako/second")),
    ];
    let harness = open(2, &[], None, cx);
    let mut session = session_with(2, &arms, None);
    session["repos"] = json!([{"repo": "github.com/acme/sync", "folder": folder("sync")}]);
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(session));
    cx.run_until_parked();
    let the_folders_own = Some(BRANCH.to_string());
    let newest = Some("tako/second".to_string());
    assert_eq!(
        shown_branches(&harness, cx),
        [newest, the_folders_own.clone()]
    );
    harness.click("arm-chip-writer-1", cx);
    let picked = Some("tako/first".to_string());
    assert_eq!(shown_branches(&harness, cx), [picked, the_folders_own]);
}
