use std::path::PathBuf;

use gpui::TestAppContext;
use serde_json::json;
use tako_protocol::arm::ArmId;
use tako_protocol::types::{SessionId, SessionState};
use tako_protocol::{RpcError, code, method};

use crate::parts::repo_badge::badge_hue;

use super::{API_FOLDER, Harness, api_session, listed_arm, open_api_session, session};
use crate::shell;

const WEB_FOLDER: &str = "/Users/example/repos/web";
const API_REPO: &str = "github.com/acme/api";

fn chip_state(harness: &Harness, arm: &str, cx: &mut TestAppContext) -> Option<String> {
    let arm = ArmId(arm.to_string());
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).chip_state(&arm, cx)
        })
        .unwrap()
}

fn arm_stopped(harness: &Harness, arm: &str, cx: &mut TestAppContext) {
    harness
        .takod
        .notify_app(method::ARM_STOPPED, Some(json!({"arm": arm})));
    cx.run_until_parked();
}

fn pick_folder(folder: Option<&str>, cx: &mut TestAppContext) {
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        folder.map(|folder| vec![PathBuf::from(folder)])
    });
    cx.run_until_parked();
}

fn web_folder_added(harness: &Harness, cx: &mut TestAppContext) {
    let mut changed = api_session(Vec::new());
    changed["folders"] = json!([API_FOLDER, WEB_FOLDER]);
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(changed));
    cx.run_until_parked();
}

#[gpui::test]
fn stop_on_a_card_stops_its_arm_and_the_card_shows_stopped(cx: &mut TestAppContext) {
    let harness = open_api_session(
        vec![
            listed_arm("codex-1", "codex", false),
            listed_arm("claude-code-1", "claude-code", false),
        ],
        cx,
    );
    harness.hover("arm-chip-claude-code-1", cx);
    harness.click("stop-claude-code-1", cx);
    assert_eq!(
        harness.takod.sent(method::ARM_STOP),
        [json!({"arm": "claude-code-1"})]
    );
    assert_eq!(
        chip_state(&harness, "claude-code-1", cx).as_deref(),
        Some("Stopping…")
    );
    assert!(!harness.is_on_screen("stop-claude-code-1", cx));
    assert_eq!(
        chip_state(&harness, "codex-1", cx).as_deref(),
        Some("Ready")
    );

    arm_stopped(&harness, "claude-code-1", cx);
    assert_eq!(
        chip_state(&harness, "claude-code-1", cx).as_deref(),
        Some("Stopped")
    );
    assert!(!harness.is_on_screen("stop-claude-code-1", cx));
    harness.hover("arm-chip-codex-1", cx);
    assert!(harness.is_on_screen("stop-codex-1", cx));
}

#[gpui::test]
fn a_stop_that_fails_shows_under_the_header(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    harness.takod.fail_with(
        method::ARM_STOP,
        RpcError::new(code::NOT_FOUND, "No arm named codex-1."),
    );
    harness.hover("arm-chip-codex-1", cx);
    harness.click("stop-codex-1", cx);
    assert!(harness.is_on_screen("header-error", cx));
    assert_eq!(
        chip_state(&harness, "codex-1", cx).as_deref(),
        Some("Ready")
    );
    assert!(harness.is_on_screen("stop-codex-1", cx));
}

fn attached_arm(arm: &str) -> serde_json::Value {
    let mut attached = listed_arm(arm, "claude-code", false);
    attached["state"] = json!("attached");
    attached
}

#[gpui::test]
fn stop_all_with_no_turn_stops_the_session_at_once(cx: &mut TestAppContext) {
    let harness = open_api_session(
        vec![
            listed_arm("codex-1", "codex", false),
            attached_arm("claude-code-1"),
        ],
        cx,
    );
    harness.click("stop-all", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_STOP),
        [json!({"session": "api"})]
    );
    assert_eq!(
        chip_state(&harness, "codex-1", cx).as_deref(),
        Some("Stopping…")
    );
    arm_stopped(&harness, "codex-1", cx);
    arm_stopped(&harness, "claude-code-1", cx);
    assert_eq!(
        chip_state(&harness, "codex-1", cx).as_deref(),
        Some("Stopped")
    );
    assert_eq!(
        chip_state(&harness, "claude-code-1", cx).as_deref(),
        Some("Stopped")
    );
}

#[gpui::test]
fn stop_all_asks_first_when_an_arm_is_in_a_turn(cx: &mut TestAppContext) {
    let harness = open_api_session(
        vec![
            listed_arm("codex-1", "codex", true),
            listed_arm("claude-code-1", "claude-code", false),
        ],
        cx,
    );
    harness.click("stop-all", cx);
    assert!(harness.is_on_screen("stop-all-question", cx));
    assert_eq!(harness.calls_to(method::SESSION_STOP), 0);

    harness.click("stop-all-confirm", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_STOP),
        [json!({"session": "api"})]
    );
    assert!(!harness.is_on_screen("stop-all-question", cx));
}

#[gpui::test]
fn a_stop_all_that_fails_shows_under_the_header(cx: &mut TestAppContext) {
    let arms = vec![
        listed_arm("codex-1", "codex", false),
        attached_arm("claude-code-1"),
    ];
    let harness = open_api_session(arms, cx);
    harness.takod.fail_with(
        method::SESSION_STOP,
        RpcError::new(code::NOT_FOUND, "No session named api."),
    );
    harness.click("stop-all", cx);
    assert!(harness.is_on_screen("header-error", cx));
    assert_eq!(
        chip_state(&harness, "codex-1", cx).as_deref(),
        Some("Ready")
    );
}

#[gpui::test]
fn add_folder_sends_the_picked_folder_and_its_badge_shows(cx: &mut TestAppContext) {
    let harness = open_api_session(Vec::new(), cx);
    assert!(harness.is_on_screen("folder-api", cx));
    harness.click("add-folder", cx);
    pick_folder(Some(WEB_FOLDER), cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_ADD_FOLDER),
        [json!({"session": "api", "folder": WEB_FOLDER})]
    );
    assert!(!harness.is_on_screen("folder-web", cx));

    web_folder_added(&harness, cx);
    assert!(harness.is_on_screen("folder-web", cx));
    assert!(!harness.is_on_screen("header-error", cx));
}

#[gpui::test]
fn an_added_folder_shows_in_the_sidebar_and_the_palette_at_once(cx: &mut TestAppContext) {
    let harness = open_api_session(Vec::new(), cx);
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), "cmd-k");
    cx.run_until_parked();
    web_folder_added(&harness, cx);
    let in_palette = window
        .read_with(cx, |workspace, cx| {
            let palette = workspace.palette().expect("the palette isn't open");
            palette.read(cx).groups()[0].rows[0].title.clone()
        })
        .unwrap();
    assert_eq!(in_palette, "api, web");

    cx.simulate_keystrokes(window.into(), "cmd-k");
    cx.run_until_parked();
    harness.click("session-search", cx);
    cx.simulate_input(window.into(), "web");
    cx.run_until_parked();
    assert!(harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn a_folder_has_its_repos_color_as_soon_as_takod_finds_the_repo(cx: &mut TestAppContext) {
    let harness = open_api_session(Vec::new(), cx);
    let hue_of = |shown: &str, cx: &mut TestAppContext| cx.update(|cx| badge_hue(shown, cx));
    assert_ne!(hue_of(API_FOLDER, cx), hue_of(API_REPO, cx));

    harness.takod.set_reply(
        method::REPO_LIST,
        json!({"repos": [{"repo": API_REPO, "folders": [API_FOLDER]}]}),
    );
    let mut changed = api_session(Vec::new());
    changed["repos"] = json!([{"repo": API_REPO, "folder": API_FOLDER}]);
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(changed));
    cx.run_until_parked();
    assert_eq!(hue_of(API_FOLDER, cx), hue_of(API_REPO, cx));
}

#[gpui::test]
fn a_canceled_folder_pick_sends_nothing(cx: &mut TestAppContext) {
    let harness = open_api_session(Vec::new(), cx);
    harness.click("add-folder", cx);
    pick_folder(None, cx);
    assert_eq!(harness.calls_to(method::SESSION_ADD_FOLDER), 0);
    assert!(!harness.is_on_screen("header-error", cx));

    harness.click("add-folder", cx);
    assert!(cx.did_prompt_for_paths());
}

#[gpui::test]
fn a_folder_takod_refuses_shows_under_the_header(cx: &mut TestAppContext) {
    let harness = open_api_session(Vec::new(), cx);
    harness.takod.fail_with(
        method::SESSION_ADD_FOLDER,
        RpcError::new(code::BAD_FOLDER, "/Users/example/repos/web isn't a folder."),
    );
    harness.click("add-folder", cx);
    pick_folder(Some(WEB_FOLDER), cx);
    assert!(harness.is_on_screen("header-error", cx));
    assert!(!harness.is_on_screen("folder-web", cx));
}

#[gpui::test(iterations = 10)]
fn a_turn_that_ends_while_the_session_loads_stays_ended(cx: &mut TestAppContext) {
    let session_with = |in_turn| api_session(vec![listed_arm("codex-1", "codex", in_turn)]);
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    harness
        .takod
        .while_it_answers(method::PERMISSION_LIST, move |takod| {
            takod.set_reply(method::SESSION_GET, session_with(false));
            let ended = json!({"arm": "codex-1", "stop_reason": "end_turn"});
            takod.notify_app(method::ARM_TURN_ENDED, Some(ended));
        });
    let connection = cx.update(|cx| shell::connection(cx));
    connection
        .update(cx, |connection, cx| {
            connection.load_session(SessionId("api".to_string()), cx)
        })
        .detach();
    cx.run_until_parked();
    let in_turn = connection.read_with(cx, |connection, _| {
        let live = connection.live_sessions();
        let live = live.session(&SessionId("api".to_string())).unwrap();
        live.info().arms[0].in_turn
    });
    assert!(!in_turn);
}

#[gpui::test(iterations = 10)]
fn a_session_that_changes_while_the_list_loads_keeps_its_newest_state(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    harness
        .takod
        .while_it_answers(method::STATUS, move |takod| {
            let mut changed = session("api", API_FOLDER);
            changed.state = SessionState::NeedsYou;
            takod.set_sessions(vec![changed]);
            let changed = json!({"session": "api", "state": "needs_you", "waits_for": null});
            takod.notify_app(method::SESSION_STATE, Some(changed));
        });
    let connection = cx.update(|cx| shell::connection(cx));
    connection
        .update(cx, |connection, cx| connection.refresh(cx))
        .detach();
    cx.run_until_parked();
    let state = connection.read_with(cx, |connection, _| connection.sessions()[0].state);
    assert_eq!(state, SessionState::NeedsYou);
}
