use std::path::{Path, PathBuf};

use gpui::{ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px};
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::storage::RepoId;
use tako_protocol::trust::{
    ChangeKind, DiffLine, DiffRun, LineChange, RepoTrust, RepoTrustFile, RepoTrustSetParams,
    TrustChange, TrustItem, TrustPlace, TrustState,
};
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::failed_arm::notify;
use super::{API_FOLDER, Harness, api_session, listed_arm, open_api_session, session};
use crate::session_view::Target;

const CLAUDE: &str = "claude-code";
const FORMAT_HOOK: &str = ".claude/hooks/format.sh";
const CHECK_HOOK: &str = ".claude/hooks/check-format.sh";

pub fn trust_report(state: TrustState) -> RepoTrust {
    RepoTrust {
        folder: PathBuf::from(API_FOLDER),
        arm: None,
        repo: Some(RepoId("github.com/acme/api".to_string())),
        state,
        digest: "3f1c".to_string(),
        items: vec![TrustItem {
            path: PathBuf::from(".agents/mcp.json"),
            hash: "77d1".to_string(),
            lines: vec!["postgres: postgres-mcp --read-only".to_string()],
            line_count: 1,
            warnings: Vec::new(),
            agents: Vec::new(),
        }],
        changes: Vec::new(),
    }
}

pub fn notify_trust(harness: &Harness, method: &str, state: TrustState, cx: &mut TestAppContext) {
    let notice = json!({ "folder": API_FOLDER, "arm": null, "repo": null, "state": state });
    harness.takod.notify_app(method, Some(notice));
    cx.run_until_parked();
}

fn long_hook() -> TrustItem {
    TrustItem {
        path: PathBuf::from(CHECK_HOOK),
        hash: "9ab2".to_string(),
        lines: (1..=10).map(|line| format!("echo {line}")).collect(),
        line_count: 412,
        warnings: Vec::new(),
        agents: vec!["Claude Code".to_string()],
    }
}

fn asked_in_session(report: RepoTrust, cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("1", API_FOLDER)]);
    let state = report.state;
    takod.set_repo_trust_report(report);
    let harness = Harness::start_with(cx, takod, true);
    harness.click("session-1", cx);
    notify_trust(&harness, method::REPO_TRUST_ASKED, state, cx);
    harness
}

fn asked_about_a_new_repo(cx: &mut TestAppContext) -> Harness {
    asked_in_session(trust_report(TrustState::Untrusted), cx)
}

fn arm(name: &str) -> ArmId {
    ArmId(name.to_string())
}

fn place(name: &str) -> TrustPlace {
    TrustPlace::Arm(arm(name))
}

pub fn arm_report(name: &str) -> RepoTrust {
    RepoTrust {
        arm: Some(arm(name)),
        items: Vec::new(),
        changes: vec![TrustChange {
            path: PathBuf::from(FORMAT_HOOK),
            kind: ChangeKind::Changed,
            lines: vec![DiffLine {
                change: LineChange::Added,
                text: "npm run format -- src".to_string(),
            }],
            line_count: 1,
            added: 1,
            removed: 0,
            warnings: Vec::new(),
            agents: vec!["Claude Code".to_string()],
        }],
        ..trust_report(TrustState::Changed)
    }
}

fn arm_with(name: &str, config: &str) -> Value {
    let mut listed = listed_arm(name, CLAUDE, true);
    listed["config"] = json!(config);
    listed
}

fn cant_start(name: &str, config: &str) -> Value {
    let mut listed = arm_with(name, config);
    listed["state"] = json!("failed");
    listed["in_turn"] = json!(false);
    listed["goes_on"] = json!(true);
    listed["failure"] = json!({
        "arm": name,
        "code": code::NOT_TRUSTED,
        "message": format!("{name} can't start."),
        "stderr": "",
        "at": "2026-12-22T09:42:00Z",
    });
    listed
}

fn session_with(arms: Vec<Value>, cx: &mut TestAppContext) -> Harness {
    let harness = open_api_session(vec![listed_arm("reader-1", CLAUDE, false)], cx);
    let names: Vec<String> = arms
        .iter()
        .map(|arm| arm["arm"].as_str().unwrap().to_string())
        .collect();
    for name in &names {
        harness.takod.set_repo_trust_report(arm_report(name));
    }
    change_session(&harness, arms, cx);
    harness
}

fn change_session(harness: &Harness, arms: Vec<Value>, cx: &mut TestAppContext) {
    let all = [vec![listed_arm("reader-1", CLAUDE, false)], arms].concat();
    notify(harness, method::SESSION_CHANGED, api_session(all), cx);
}

fn picked(harness: &Harness, cx: &mut TestAppContext) -> Option<Target> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).picked().cloned()
        })
        .unwrap()
}

fn chip_state(harness: &Harness, name: &str, cx: &mut TestAppContext) -> Option<String> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            view.chip_state(&arm(name), cx)
        })
        .unwrap()
}

pub fn detail(harness: &Harness, cx: &mut TestAppContext) -> String {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            let prompt = view.trust_prompt().read(cx);
            prompt.question().unwrap().detail()
        })
        .unwrap()
}

fn progress(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            let prompt = view.trust_prompt().read(cx);
            prompt.question().unwrap().progress()
        })
        .unwrap()
}

fn lines_open(harness: &Harness, cx: &mut TestAppContext) -> Option<(usize, usize)> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            let prompt = view.trust_prompt().read(cx);
            prompt
                .opened(CHECK_HOOK)
                .map(|opened| (opened.line_count(), opened.first_in_view()))
        })
        .unwrap()
}

#[gpui::test]
fn an_asked_repo_shows_the_prompt_under_the_session_header(cx: &mut TestAppContext) {
    let harness = asked_about_a_new_repo(cx);
    assert_eq!(harness.calls_to(method::REPO_TRUST_GET), 1);
    assert!(harness.is_on_screen("trust-prompt", cx));
    assert!(harness.is_on_screen("session-header", cx));
    assert!(!harness.is_on_screen("composer", cx));
    assert!(!harness.is_on_screen("trust-reload-notice", cx));
}

#[gpui::test]
fn trust_sends_the_digest_the_prompt_showed(cx: &mut TestAppContext) {
    let harness = asked_about_a_new_repo(cx);
    harness.click("trust-button", cx);
    assert_eq!(
        harness.takod.trust_writes(),
        [RepoTrustSetParams {
            place: TrustPlace::from(Path::new(API_FOLDER)),
            digest: "3f1c".to_string(),
        }]
    );
    assert!(!harness.is_on_screen("trust-prompt", cx));
    assert!(!harness.is_on_screen("trust-banner", cx));
}

#[gpui::test]
fn not_now_sends_nothing_and_review_shows_the_prompt_again(cx: &mut TestAppContext) {
    let harness = asked_about_a_new_repo(cx);
    harness.click("not-now-button", cx);
    assert!(!harness.is_on_screen("trust-prompt", cx));
    assert!(harness.is_on_screen("trust-banner", cx));
    assert!(harness.takod.trust_writes().is_empty());

    harness.click("review-button", cx);
    assert!(harness.is_on_screen("trust-prompt", cx));
}

#[gpui::test]
fn files_that_changed_while_the_prompt_was_open_load_a_new_prompt(cx: &mut TestAppContext) {
    let harness = asked_about_a_new_repo(cx);
    let mut newer = trust_report(TrustState::Untrusted);
    newer.digest = "8d02".to_string();
    newer.items[0].hash = "c5d0".to_string();
    harness.takod.set_repo_trust_report(newer);
    let changed = RpcError::new(code::TRUST_CHANGED, "The repo's config changed.");
    harness.takod.fail_next_trust_with(changed);
    harness.click("trust-button", cx);
    assert!(harness.is_on_screen("trust-reload-notice", cx));

    harness.click("trust-button", cx);
    let digests: Vec<String> = harness
        .takod
        .trust_writes()
        .into_iter()
        .map(|write| write.digest)
        .collect();
    assert_eq!(digests, ["3f1c", "8d02"]);
}

#[gpui::test]
fn a_repo_trusted_elsewhere_closes_the_prompt(cx: &mut TestAppContext) {
    let harness = asked_about_a_new_repo(cx);
    notify_trust(
        &harness,
        method::REPO_TRUST_CHANGED,
        TrustState::Trusted,
        cx,
    );
    assert!(!harness.is_on_screen("trust-prompt", cx));
    assert!(!harness.is_on_screen("trust-banner", cx));
}

#[gpui::test]
fn show_all_opens_every_line_in_a_box_that_scrolls(cx: &mut TestAppContext) {
    let mut report = trust_report(TrustState::Untrusted);
    report.items = vec![long_hook()];
    let harness = asked_in_session(report, cx);
    let lines: Vec<String> = (1..=412).map(|line| format!("echo {line}")).collect();
    let file = RepoTrustFile {
        runs: vec![DiffRun {
            change: LineChange::Same,
            text: lines.join("\n"),
        }],
    };
    harness
        .takod
        .set_repo_trust_file(Path::new(CHECK_HOOK), file);
    harness.click("show-all-.claude/hooks/check-format.sh", cx);
    assert_eq!(lines_open(&harness, cx), Some((412, 0)));

    scroll("trust-every-line", -190., &harness, cx);
    assert_eq!(lines_open(&harness, cx), Some((412, 10)));

    harness.click("show-all-.claude/hooks/check-format.sh", cx);
    assert_eq!(lines_open(&harness, cx), None);
}

fn scroll(selector: &'static str, distance: f32, harness: &Harness, cx: &mut TestAppContext) {
    let mut window = VisualTestContext::from_window(harness.window(cx).into(), cx);
    let position = window.debug_bounds(selector).unwrap().center();
    window.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(distance))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
fn show_all_loads_the_prompt_again_when_the_file_changed(cx: &mut TestAppContext) {
    let mut report = trust_report(TrustState::Untrusted);
    report.items = vec![long_hook()];
    let harness = asked_in_session(report, cx);
    harness.click("show-all-.claude/hooks/check-format.sh", cx);
    assert_eq!(harness.calls_to(method::REPO_TRUST_GET), 2);
    assert_eq!(lines_open(&harness, cx), None);
}

#[gpui::test]
fn an_arm_that_asks_is_picked_and_its_prompt_takes_the_thread(cx: &mut TestAppContext) {
    let harness = session_with(vec![arm_with("writer-1", "off")], cx);
    assert_eq!(picked(&harness, cx), Some(Target::Arm(arm("writer-1"))));
    assert!(harness.is_on_screen("trust-prompt", cx));
    assert!(harness.is_on_screen("arm-chips", cx));
    assert!(!harness.is_on_screen("transcript", cx));
    assert!(!harness.is_on_screen("config-off-writer-1", cx));
    assert_eq!(progress(&harness, cx), None);
}

#[gpui::test]
fn you_can_look_at_another_arm_while_one_asks(cx: &mut TestAppContext) {
    let harness = session_with(vec![arm_with("writer-1", "off")], cx);
    harness.click("arm-chip-reader-1", cx);
    assert!(!harness.is_on_screen("trust-prompt", cx));
    assert!(harness.is_on_screen("transcript", cx));
    harness.click("arm-chip-writer-1", cx);
    assert!(harness.is_on_screen("trust-prompt", cx));
}

#[gpui::test]
fn not_now_for_an_arm_shows_its_config_is_off(cx: &mut TestAppContext) {
    let harness = session_with(vec![arm_with("writer-1", "off")], cx);
    harness.click("not-now-button", cx);
    assert!(harness.is_on_screen("trust-banner", cx));
    assert!(harness.is_on_screen("transcript", cx));
    assert!(harness.is_on_screen("config-off-writer-1", cx));
    assert_eq!(
        chip_state(&harness, "writer-1", cx).as_deref(),
        Some("Working, config off")
    );
    harness.click("review-button", cx);
    assert!(harness.is_on_screen("trust-prompt", cx));
}

#[gpui::test]
fn several_arms_ask_one_after_the_other(cx: &mut TestAppContext) {
    let harness = session_with(vec![arm_with("writer-1", "off")], cx);
    for name in ["tester-1", "reviewer-1"] {
        harness.takod.set_repo_trust_report(arm_report(name));
    }
    let arms = ["writer-1", "tester-1", "reviewer-1"].map(|name| arm_with(name, "off"));
    change_session(&harness, arms.to_vec(), cx);
    assert_eq!(progress(&harness, cx).as_deref(), Some("1 of 3"));
    assert_eq!(
        detail(&harness, cx),
        "Your answer counts only in writer-1's worktree. tester-1 and reviewer-1 are next."
    );
    harness.click("not-now-button", cx);
    assert_eq!(picked(&harness, cx), Some(Target::Arm(arm("tester-1"))));
    assert_eq!(progress(&harness, cx).as_deref(), Some("2 of 3"));
    harness.click("trust-button", cx);
    assert_eq!(picked(&harness, cx), Some(Target::Arm(arm("reviewer-1"))));
    harness.click("not-now-button", cx);
    assert!(!harness.is_on_screen("trust-prompt", cx));
    let places: Vec<TrustPlace> = harness
        .takod
        .trust_writes()
        .into_iter()
        .map(|write| write.place)
        .collect();
    assert_eq!(places, [place("tester-1")]);
}

#[gpui::test]
fn after_trust_the_arm_can_start_again_with_its_config(cx: &mut TestAppContext) {
    let harness = session_with(vec![arm_with("writer-1", "off")], cx);
    harness.click("trust-button", cx);
    assert_eq!(harness.takod.trust_writes()[0].place, place("writer-1"));
    assert!(harness.takod.sent(method::ARM_START_AGAIN).is_empty());

    change_session(&harness, vec![arm_with("writer-1", "on_at_next_start")], cx);
    assert!(harness.is_on_screen("config-off-writer-1", cx));
    harness.click("use-the-config", cx);
    assert_eq!(
        harness.takod.sent(method::ARM_START_AGAIN),
        [json!({"arm": "writer-1"})]
    );
    assert!(!harness.is_on_screen("trust-banner", cx));
    assert!(harness.is_on_screen("starting-again", cx));
}

#[gpui::test]
fn an_arm_that_cant_skip_the_config_starts_after_trust(cx: &mut TestAppContext) {
    let harness = session_with(vec![cant_start("writer-1", "off")], cx);
    harness.click("not-now-button", cx);
    assert!(!harness.is_on_screen("trust-banner", cx));
    assert!(!harness.is_on_screen("start-again", cx));
    assert!(!harness.is_on_screen("ask-an-agent", cx));

    harness.click("review-arm", cx);
    harness.click("trust-button", cx);
    assert_eq!(harness.takod.trust_writes()[0].place, place("writer-1"));
    assert_eq!(
        harness.takod.sent(method::ARM_START_AGAIN),
        [json!({"arm": "writer-1"})]
    );
}

#[gpui::test]
fn an_arm_stopped_by_the_repos_config_opens_the_repos_prompt(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![cant_start("writer-1", "on")], cx);
    harness
        .takod
        .set_repo_trust_report(trust_report(TrustState::Untrusted));
    notify_trust(
        &harness,
        method::REPO_TRUST_ASKED,
        TrustState::Untrusted,
        cx,
    );
    harness.click("not-now-button", cx);
    assert!(harness.is_on_screen("trust-banner", cx));
    harness.click("review-arm", cx);
    assert!(harness.is_on_screen("trust-prompt", cx));

    harness.click("trust-button", cx);
    assert!(harness.is_on_screen("start-again", cx));
}
