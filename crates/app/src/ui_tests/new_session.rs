use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Bounds, Pixels, TestAppContext, VisualTestContext, px, size};
use serde_json::{Map, Value, json};
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::{API_FOLDER, Harness, WEB_FOLDER, api_session, ready_agent, session, type_in_composer};
use crate::labels;
use crate::new_session::NewSessionView;
use crate::workspace::Selection;

const TASK: &str = "Add retry with backoff";
const OPENED: &str = "opened-3";
const INFRA_FOLDER: &str = "/Users/example/repos/infra";

fn takod_with_two_sessions() -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER), session("web", WEB_FOLDER)]);
    takod.set_reply(method::REPO_BRANCH, json!({"branch": "main"}));
    takod.set_reply(
        method::REPO_LIST,
        json!({"repos": [
            {"repo": "github.com/acme/api", "folders": [API_FOLDER]},
            {"repo": "github.com/acme/web", "folders": [WEB_FOLDER]},
        ]}),
    );
    takod.set_reply(
        method::AGENT_LIST,
        json!({"agents": [ready_agent("claude-code"), ready_agent("codex")]}),
    );
    let mut opened = api_session(vec![]);
    opened["session"] = json!(OPENED);
    takod.set_reply(method::SESSION_GET, opened);
    takod
}

fn start(cx: &mut TestAppContext) -> Harness {
    Harness::start_with(cx, takod_with_two_sessions(), true)
}

fn press(harness: &Harness, keys: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_keystrokes(window.into(), keys);
    cx.run_until_parked();
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn read<R>(
    harness: &Harness,
    cx: &mut TestAppContext,
    read: impl FnOnce(&NewSessionView, &gpui::App) -> R,
) -> R {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            read(workspace.new_session_view().read(cx), cx)
        })
        .unwrap()
}

fn typed(harness: &Harness, cx: &mut TestAppContext) -> String {
    read(harness, cx, |view, cx| view.typed(cx))
}

fn error(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    read(harness, cx, |view, _| view.error().map(str::to_string))
}

fn folders(harness: &Harness, cx: &mut TestAppContext) -> Vec<String> {
    read(harness, cx, |view, _| view.folder_names_and_branches())
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

fn opened(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::SESSION_OPEN)
}

fn pick_folder(folder: &'static str, cx: &mut TestAppContext) {
    cx.simulate_path_prompt_response(move |_| Some(vec![PathBuf::from(folder)]));
    cx.run_until_parked();
}

fn waiting_text(harness: &Harness, cx: &mut TestAppContext) -> String {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap()
}

#[gpui::test]
fn the_app_opens_on_the_page_with_the_newest_folder_and_its_branch(cx: &mut TestAppContext) {
    let harness = start(cx);
    for part in ["new-session-header", "hero-logo", "composer"] {
        assert!(harness.is_on_screen(part, cx), "{part} isn't on screen");
    }
    assert!(!harness.is_on_screen("empty-state", cx));
    assert_eq!(
        read(&harness, cx, |view, _| view.folder_names_and_branches()),
        [("api".to_string(), Some("main".to_string()))]
    );
    assert!(opened(&harness).is_empty());
}

fn place_of(harness: &Harness, part: &'static str, cx: &mut TestAppContext) -> Bounds<Pixels> {
    VisualTestContext::from_window(harness.window(cx).into(), cx)
        .debug_bounds(part)
        .unwrap_or_else(|| panic!("{part} isn't on screen"))
}

fn gap_over_the_composer(harness: &Harness, cx: &mut TestAppContext) -> Pixels {
    place_of(harness, "composer", cx).top() - place_of(harness, "hero", cx).bottom()
}

#[gpui::test]
fn after_you_send_the_composer_keeps_its_gap_and_its_height(cx: &mut TestAppContext) {
    let harness = start(cx);
    type_in_composer(&harness, TASK, cx);
    let gap = gap_over_the_composer(&harness, cx);
    let height = place_of(&harness, "composer", cx).size.height;
    harness.click("send-button", cx);
    assert!(harness.is_on_screen("new-arm-state", cx));
    assert_eq!(gap_over_the_composer(&harness, cx), gap);
    assert_eq!(place_of(&harness, "composer", cx).size.height, height);
}

#[gpui::test]
fn after_you_send_the_composer_moves_only_to_the_side(cx: &mut TestAppContext) {
    let harness = start(cx);
    VisualTestContext::from_window(harness.window(cx).into(), cx)
        .simulate_resize(size(px(1_440.), px(900.)));
    type_in_composer(&harness, TASK, cx);
    let on_the_page = place_of(&harness, "composer", cx);
    harness.click("send-button", cx);
    let composer = place_of(&harness, "composer", cx);
    assert_eq!(composer.top(), on_the_page.top());
    assert!(composer.left() < on_the_page.left());
    assert!(composer.right() < place_of(&harness, "side-pane", cx).left());
}

#[gpui::test]
fn with_no_folder_enter_sends_right_away(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    assert!(harness.is_on_screen("new-session-page", cx));
    assert!(harness.is_on_screen("no-sessions-yet", cx));
    harness.click("new-session", cx);
    type_text(&harness, TASK, cx);
    press(&harness, "enter", cx);
    assert!(!cx.did_prompt_for_paths());
    assert_eq!(
        opened(&harness),
        [json!({"folders": [], "model": null, "new": true})]
    );
    let listed = harness.takod.sent(method::SESSION_GET);
    assert_eq!(listed.last().unwrap()["session"], "opened-1");
}

#[gpui::test]
fn send_waits_until_tako_knows_your_last_folder(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, takod_with_two_sessions(), false);
    type_in_composer(&harness, TASK, cx);
    press(&harness, "enter", cx);
    assert!(opened(&harness).is_empty());
    assert_eq!(typed(&harness, cx).trim_end(), TASK);
}

#[gpui::test]
fn with_no_folder_and_no_text_enter_does_nothing(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    harness.click("composer-input", cx);
    press(&harness, "enter", cx);
    assert!(!cx.did_prompt_for_paths());
}

#[gpui::test]
fn with_no_known_folder_the_menu_still_has_no_folder_and_the_picker(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    harness.click("folder-button", cx);
    assert!(harness.is_on_screen(NO_FOLDER_CHECK, cx));
    harness.click("choose-another-folder", cx);
    pick_folder(INFRA_FOLDER, cx);
    assert_eq!(folders(&harness, cx), ["infra"]);
    type_text(&harness, TASK, cx);
    assert_eq!(typed(&harness, cx), TASK);
}

#[gpui::test]
fn no_folder_is_the_first_row_and_takes_your_folders_away(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    harness.click(WEB_ROW, cx);
    assert!(!harness.is_on_screen(NO_FOLDER_CHECK, cx));
    let first = place_of(&harness, NO_FOLDER_ROW, cx);
    assert!(first.bottom() <= place_of(&harness, API_ROW, cx).top());
    assert!(harness.is_on_screen("folder-detail-Just ask or learn", cx));

    harness.click(NO_FOLDER_ROW, cx);
    assert!(harness.is_on_screen(NO_FOLDER_CHECK, cx));
    assert!(!harness.is_on_screen(API_CHECK, cx));
    assert!(folders(&harness, cx).is_empty());

    harness.click(WEB_ROW, cx);
    assert!(!harness.is_on_screen(NO_FOLDER_CHECK, cx));
    assert_eq!(folders(&harness, cx), ["web"]);
}

#[gpui::test]
fn no_folder_works_with_the_keyboard_and_the_search(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    press(&harness, "up", cx);
    assert!(is_on(&harness, ON_NO_FOLDER, cx));
    press(&harness, "enter", cx);
    assert!(folders(&harness, cx).is_empty());

    type_text(&harness, "no fol", cx);
    assert!(harness.is_on_screen(NO_FOLDER_ROW, cx));
    assert!(!harness.is_on_screen(API_ROW, cx));
}

#[gpui::test]
fn after_you_pick_no_folder_the_session_opens_with_none(cx: &mut TestAppContext) {
    let harness = start(cx);
    type_in_composer(&harness, TASK, cx);
    harness.click("folder-button", cx);
    harness.click(NO_FOLDER_ROW, cx);
    press(&harness, "escape", cx);
    harness.click("send-button", cx);
    assert_eq!(opened(&harness)[0]["folders"], json!([]));
}

#[gpui::test]
fn after_plus_folder_you_can_type_right_away(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    harness.click("add-folder", cx);
    pick_folder(INFRA_FOLDER, cx);
    type_text(&harness, TASK, cx);
    assert_eq!(typed(&harness, cx), TASK);
}

#[gpui::test]
fn cmd_n_uses_the_folder_you_came_from_and_opens_nothing(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("session-web", cx);
    press(&harness, "cmd-n", cx);
    assert_eq!(folders(&harness, cx), ["web"]);
    type_text(&harness, TASK, cx);
    assert_eq!(typed(&harness, cx), TASK);
    assert!(opened(&harness).is_empty());
}

#[gpui::test]
fn sending_opens_a_session_and_starts_an_arm_with_the_text(cx: &mut TestAppContext) {
    let harness = start(cx);
    type_in_composer(&harness, TASK, cx);
    press(&harness, "enter", cx);
    assert_eq!(
        opened(&harness),
        [json!({"folders": [API_FOLDER], "model": null, "new": true})]
    );
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId(OPENED.to_string()))
    );
    let started = harness.takod.sent(method::ARM_START);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["session"], OPENED);
    assert_eq!(started[0]["prompt"], TASK);
    assert_eq!(started[0]["agent"], "claude-code");
    assert_eq!(typed(&harness, cx), "");
}

#[gpui::test]
fn the_model_you_pick_goes_to_the_session_and_its_agent_to_the_arm(cx: &mut TestAppContext) {
    let harness = start(cx);
    type_in_composer(&harness, TASK, cx);
    harness.click("model-button", cx);
    harness.click("model-agent-codex", cx);
    press(&harness, "escape", cx);
    harness.click("send-button", cx);
    assert_eq!(opened(&harness)[0]["model"], json!({"agent": "codex"}));
    assert_eq!(harness.takod.sent(method::ARM_START)[0]["agent"], "codex");
}

#[gpui::test]
fn a_new_default_model_in_the_settings_reaches_the_open_app(cx: &mut TestAppContext) {
    let harness = start(cx);
    let settings = Map::from_iter([("model".to_string(), json!({"agent": "codex"}))]);
    harness.takod.set_settings_file(settings);
    let changed = json!({"keys": [["model"]]});
    harness
        .takod
        .notify_app(method::SETTINGS_CHANGED, Some(changed));
    cx.run_until_parked();
    type_in_composer(&harness, TASK, cx);
    press(&harness, "enter", cx);
    assert_eq!(harness.takod.sent(method::ARM_START)[0]["agent"], "codex");
}

#[gpui::test]
fn a_double_enter_opens_one_session(cx: &mut TestAppContext) {
    let harness = start(cx);
    type_in_composer(&harness, TASK, cx);
    press(&harness, "enter enter", cx);
    assert_eq!(opened(&harness).len(), 1);
    assert_eq!(harness.calls_to(method::ARM_START), 1);
}

#[gpui::test]
fn no_text_opens_nothing(cx: &mut TestAppContext) {
    let harness = start(cx);
    type_in_composer(&harness, "  ", cx);
    press(&harness, "enter", cx);
    harness.click("send-button", cx);
    assert!(opened(&harness).is_empty());
}

#[gpui::test]
fn a_session_that_cant_open_keeps_the_text_and_says_why(cx: &mut TestAppContext) {
    let harness = start(cx);
    let gone = RpcError::bad_folder(&PathBuf::from(API_FOLDER));
    harness.takod.fail_with(method::SESSION_OPEN, gone);
    type_in_composer(&harness, TASK, cx);
    harness.click("send-button", cx);
    assert_eq!(harness.selection(cx), Selection::Home);
    assert_eq!(typed(&harness, cx), TASK);
    assert!(harness.is_on_screen("composer-error", cx));
    assert!(error(&harness, cx).unwrap().contains(API_FOLDER));
}

#[gpui::test]
fn an_arm_that_cant_start_leaves_the_text_in_the_new_session(cx: &mut TestAppContext) {
    let harness = start(cx);
    let refused = RpcError::not_found("agent", "claude-code");
    harness.takod.fail_with(method::ARM_START, refused);
    type_in_composer(&harness, TASK, cx);
    press(&harness, "enter", cx);
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId(OPENED.to_string()))
    );
    assert_eq!(waiting_text(&harness, cx), TASK);
    assert!(harness.is_on_screen("composer-error", cx));
    assert_eq!(opened(&harness).len(), 1);
}

#[gpui::test]
fn unsent_text_and_its_folder_wait_while_you_look_at_a_session(cx: &mut TestAppContext) {
    let harness = start(cx);
    type_in_composer(&harness, TASK, cx);
    harness.click("session-web", cx);
    harness.click("new-session", cx);
    assert_eq!(typed(&harness, cx), TASK);
    assert_eq!(folders(&harness, cx), ["api"]);
}

const NO_FOLDER_ROW: &str = "use-no-folder";
const NO_FOLDER_CHECK: &str = "checked-use-no-folder";
const ON_NO_FOLDER: &str = "your-row-use-no-folder";
const API_ROW: &str = "use-folder-/Users/example/repos/api";
const WEB_ROW: &str = "use-folder-/Users/example/repos/web";
const API_CHECK: &str = "checked-/Users/example/repos/api";
const WEB_CHECK: &str = "checked-/Users/example/repos/web";

#[gpui::test]
fn the_folder_menu_checks_several_folders_and_stays_open(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    assert!(harness.is_on_screen(API_CHECK, cx));
    assert!(!harness.is_on_screen(WEB_CHECK, cx));
    harness.click(WEB_ROW, cx);
    assert!(harness.is_on_screen("folder-menu", cx));
    assert!(harness.is_on_screen(API_CHECK, cx));
    assert!(harness.is_on_screen(WEB_CHECK, cx));
    assert_eq!(folders(&harness, cx), ["api", "web"]);

    harness.click(API_ROW, cx);
    assert!(!harness.is_on_screen(API_CHECK, cx));
    assert_eq!(folders(&harness, cx), ["web"]);
    press(&harness, "escape", cx);
    type_text(&harness, TASK, cx);
    harness.click("send-button", cx);
    assert_eq!(opened(&harness)[0]["folders"], json!([WEB_FOLDER]));
}

#[gpui::test]
fn the_folder_menu_works_with_the_keyboard(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    press(&harness, "down enter", cx);
    assert_eq!(folders(&harness, cx), ["api", "web"]);
    press(&harness, "enter", cx);
    assert_eq!(folders(&harness, cx), ["api"]);

    type_text(&harness, "we", cx);
    assert!(!harness.is_on_screen(API_ROW, cx));
    press(&harness, "enter", cx);
    assert_eq!(folders(&harness, cx), ["api", "web"]);

    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen("folder-menu", cx));
    type_text(&harness, TASK, cx);
    assert_eq!(typed(&harness, cx), TASK);
}

const ON_API: &str = "your-row-use-folder-/Users/example/repos/api";
const ON_WEB: &str = "your-row-use-folder-/Users/example/repos/web";
const ON_CHOOSE_ANOTHER: &str = "your-row-choose-another-folder";

fn is_on(harness: &Harness, row: &str, cx: &mut TestAppContext) -> bool {
    let rows = [ON_NO_FOLDER, ON_API, ON_WEB, ON_CHOOSE_ANOTHER];
    let marked: Vec<&str> = rows
        .into_iter()
        .filter(|row| harness.is_on_screen(row, cx))
        .collect();
    marked == [row]
}

#[gpui::test]
fn the_border_follows_the_arrow_keys_and_a_check_stays_on_its_row(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    assert!(is_on(&harness, ON_API, cx));
    assert!(harness.is_on_screen(API_CHECK, cx));

    press(&harness, "down", cx);
    assert!(is_on(&harness, ON_WEB, cx));
    assert!(harness.is_on_screen(API_CHECK, cx));
    assert!(!harness.is_on_screen(WEB_CHECK, cx));

    press(&harness, "enter", cx);
    assert!(is_on(&harness, ON_WEB, cx));
    assert!(harness.is_on_screen(WEB_CHECK, cx));

    press(&harness, "down", cx);
    assert!(is_on(&harness, ON_CHOOSE_ANOTHER, cx));
}

#[gpui::test]
fn the_border_follows_the_mouse_and_moves_nothing_in_the_row(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    harness.hover(WEB_ROW, cx);
    assert!(is_on(&harness, ON_WEB, cx));
    let check = place_of(&harness, API_CHECK, cx);
    let row = place_of(&harness, API_ROW, cx);

    harness.hover(API_ROW, cx);
    assert!(is_on(&harness, ON_API, cx));
    assert_eq!(place_of(&harness, API_CHECK, cx), check);
    assert_eq!(place_of(&harness, API_ROW, cx), row);
    assert_eq!(place_of(&harness, ON_API, cx), row);
}

#[gpui::test]
fn after_a_click_in_the_folder_menu_you_can_still_search(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    harness.click(WEB_ROW, cx);
    type_text(&harness, "we", cx);
    assert!(harness.is_on_screen(WEB_ROW, cx));
    assert!(!harness.is_on_screen(API_ROW, cx));
    assert_eq!(typed(&harness, cx), "");
}

#[gpui::test]
fn with_every_folder_unchecked_the_page_has_no_folder_and_keeps_your_text(cx: &mut TestAppContext) {
    let harness = start(cx);
    type_in_composer(&harness, TASK, cx);
    harness.click("folder-button", cx);
    harness.click(API_ROW, cx);
    assert!(folders(&harness, cx).is_empty());
    assert!(harness.is_on_screen(API_ROW, cx));
    assert!(harness.is_on_screen(NO_FOLDER_CHECK, cx));
    press(&harness, "escape", cx);

    harness.click("session-web", cx);
    harness.click("new-session", cx);
    assert!(folders(&harness, cx).is_empty());
    assert_eq!(typed(&harness, cx), TASK);

    harness.click("folder-button", cx);
    harness.click(WEB_ROW, cx);
    press(&harness, "escape", cx);
    harness.click("send-button", cx);
    assert_eq!(opened(&harness)[0]["folders"], json!([WEB_FOLDER]));
}

#[gpui::test]
fn each_folder_shows_when_you_last_used_it(cx: &mut TestAppContext) {
    let harness = start(cx);
    let now = jiff::Timestamp::now().as_second();
    harness.takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [
                {"repo": "github.com/acme/web", "folders": [WEB_FOLDER]},
                {"repo": "github.com/acme/api", "folders": [API_FOLDER]},
            ],
            "last_used": {API_FOLDER: now, WEB_FOLDER: now - 8 * 86_400},
        }),
    );
    harness.click("session-api", cx);
    press(&harness, "cmd-n", cx);
    harness.click("folder-button", cx);
    assert!(harness.is_on_screen("folder-detail-today", cx));
    assert!(harness.is_on_screen("folder-detail-last week", cx));
}

#[gpui::test]
fn two_folders_with_the_same_name_show_their_paths(cx: &mut TestAppContext) {
    let harness = start(cx);
    let now = jiff::Timestamp::now().as_second();
    harness.takod.set_reply(
        method::REPO_LIST,
        json!({
            "repos": [
                {"repo": "github.com/acme/api", "folders": [API_FOLDER, "/srv/old/api"]},
                {"repo": "github.com/acme/web", "folders": [WEB_FOLDER]},
            ],
            "last_used": {API_FOLDER: now, "/srv/old/api": now, WEB_FOLDER: now},
        }),
    );
    harness.click("session-api", cx);
    press(&harness, "cmd-n", cx);
    harness.click("folder-button", cx);
    for detail in [
        "folder-detail-/Users/example/repos/api",
        "folder-detail-/srv/old/api",
        "folder-detail-today",
    ] {
        assert!(harness.is_on_screen(detail, cx), "{detail} isn't on screen");
    }
}

#[gpui::test]
fn after_you_close_the_folder_menu_shortcuts_and_typing_work(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    press(&harness, "escape", cx);
    type_text(&harness, TASK, cx);
    assert_eq!(typed(&harness, cx), TASK);
    harness.click("session-web", cx);
    press(&harness, "cmd-n", cx);
    assert_eq!(harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn a_search_with_no_match_still_offers_another_folder(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    type_text(&harness, "zzz", cx);
    assert!(harness.is_on_screen("no-folder-matches", cx));
    press(&harness, "enter", cx);
    pick_folder(INFRA_FOLDER, cx);
    assert_eq!(folders(&harness, cx), ["api", "infra"]);
}

#[gpui::test]
fn choose_another_folder_opens_the_macos_picker(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("folder-button", cx);
    harness.click("choose-another-folder", cx);
    pick_folder(INFRA_FOLDER, cx);
    assert_eq!(folders(&harness, cx), ["api", "infra"]);

    harness.click("folder-button", cx);
    press(&harness, "cmd-o", cx);
    assert!(!harness.is_on_screen("folder-menu", cx));
    pick_folder(WEB_FOLDER, cx);
    assert_eq!(folders(&harness, cx), ["api", "infra", "web"]);
}

#[gpui::test]
fn plus_folder_adds_a_second_folder(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("add-folder", cx);
    pick_folder(WEB_FOLDER, cx);
    harness.click("add-folder", cx);
    pick_folder(WEB_FOLDER, cx);
    assert_eq!(folders(&harness, cx), ["api", "web"]);
    type_in_composer(&harness, TASK, cx);
    press(&harness, "enter", cx);
    assert_eq!(
        opened(&harness)[0]["folders"],
        json!([API_FOLDER, WEB_FOLDER])
    );
}

#[gpui::test]
fn the_page_reads_the_branch_each_time_you_open_it(cx: &mut TestAppContext) {
    let harness = start(cx);
    let before = harness.calls_to(method::REPO_BRANCH);
    press(&harness, "cmd-n", cx);
    assert_eq!(harness.calls_to(method::REPO_BRANCH), before);
    harness.click("session-api", cx);
    press(&harness, "cmd-n", cx);
    assert_eq!(harness.calls_to(method::REPO_BRANCH), before + 1);
}

#[test]
fn the_line_under_the_title_names_every_folder() {
    let names = ["api".to_string(), "web".to_string()];
    assert_eq!(
        labels::new_session_folders(&names),
        "This session opens in api, web. Add more folders in the top bar."
    );
    assert_eq!(labels::in_folders(&names), "in: api, web");
    assert_eq!(
        labels::new_session_folders(&[]),
        "This session has no folder. You can add one any time."
    );
    assert_eq!(labels::in_folders(&[]), "in: No folder");
}
