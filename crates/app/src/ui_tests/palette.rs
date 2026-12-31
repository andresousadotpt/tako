use std::path::PathBuf;

use gpui::TestAppContext;
use serde_json::json;
use tako_protocol::types::{SessionId, SessionState};
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;

use super::{
    API_FOLDER, Harness, WEB_FOLDER, ask, asked_to_run, change_state, in_state, listed_arm,
    open_api_session, open_api_session_with, ready_agent, session, type_in_composer,
};
use crate::appearance::{self, Appearance};
use crate::labels;
use crate::link_state::LinkState;
use crate::pages::Page;
use crate::palette::instead::Instead;
use crate::palette::rows::{Note, Row};
use crate::shell;
use crate::workspace::Selection;

mod files;
mod folders;
mod links;
mod loops;
mod notes;
mod panel;
mod symbols;
mod text;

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

fn is_open(harness: &Harness, cx: &mut TestAppContext) -> bool {
    harness.is_on_screen("command-palette", cx)
}

fn headings(harness: &Harness, cx: &mut TestAppContext) -> Vec<String> {
    read_palette(harness, cx, |palette, _| {
        palette
            .groups()
            .iter()
            .map(|group| group.heading.to_string())
            .collect()
    })
}

fn titles(harness: &Harness, cx: &mut TestAppContext) -> Vec<String> {
    read_palette(harness, cx, |palette, _| {
        palette
            .groups()
            .iter()
            .flat_map(|group| &group.rows)
            .map(|row| row.title.clone())
            .collect()
    })
}

fn selected(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    read_palette(harness, cx, |palette, _| {
        palette.selected_row().map(|row| row.title.clone())
    })
}

fn read_palette<T>(
    harness: &Harness,
    cx: &mut TestAppContext,
    read: impl FnOnce(&crate::palette::view::PaletteView, &gpui::App) -> T,
) -> T {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let palette = workspace.palette().expect("the palette isn't open");
            read(palette.read(cx), cx)
        })
        .unwrap()
}

fn notes(harness: &Harness, cx: &mut TestAppContext) -> Vec<Note> {
    read_palette(harness, cx, |palette, _| {
        let groups = palette.groups().iter();
        groups.flat_map(|group| group.notes.clone()).collect()
    })
}

fn message(harness: &Harness, cx: &mut TestAppContext) -> String {
    read_palette(harness, cx, |palette, _| match palette.instead_of_rows() {
        Some(Instead::Message(message)) => message.title.clone(),
        Some(Instead::WrongPattern(error)) => error.clone(),
        Some(Instead::Finding(text)) => text.to_string(),
        None => String::new(),
    })
}

fn hints(harness: &Harness, cx: &mut TestAppContext) -> Vec<&'static str> {
    read_palette(harness, cx, |palette, _| palette.footer_hints())
}

fn composer_text(harness: &Harness, cx: &mut TestAppContext) -> String {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap()
}

const SYNC_FOLDER: &str = "/Users/example/repos/sync-service";

fn with_a_repo() -> std::sync::Arc<FakeTakod> {
    let takod = two_sessions();
    takod.set_reply(
        method::REPO_LIST,
        json!({"repos": [
            {"repo": "github.com/acme/sync-service", "folders": [SYNC_FOLDER]},
        ]}),
    );
    takod
}

fn error(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    read_palette(harness, cx, |palette, _| {
        palette.error().map(str::to_string)
    })
}

const TASK: &str = "login sometimes fails on the first try";

const NEW_SESSION: &str = "opened-2";

fn start_a_task(harness: &Harness, cx: &mut TestAppContext) {
    let mut new_session = super::api_session(vec![]);
    new_session["session"] = json!(NEW_SESSION);
    harness.takod.set_reply(method::SESSION_GET, new_session);
    press(harness, "cmd-k", cx);
    type_text(harness, TASK, cx);
    press(harness, "enter", cx);
}

fn refuse_new_arms(harness: &Harness) {
    let error = RpcError::not_found("agent", "claude-code");
    harness.takod.fail_with(method::ARM_START, error);
}

fn show_the_api_session(harness: &Harness, cx: &mut TestAppContext) {
    harness
        .takod
        .set_reply(method::SESSION_GET, super::api_session(vec![]));
    harness.click("session-api", cx);
}

fn started_arms(harness: &Harness) -> Vec<serde_json::Value> {
    harness.takod.sent(method::ARM_START)
}

fn composer_error(harness: &Harness, cx: &mut TestAppContext) -> bool {
    harness.is_on_screen("composer-error", cx)
}

fn lose_takod(harness: &Harness, cx: &mut TestAppContext) {
    harness.set_reachable(false);
    harness.takod.close();
    cx.run_until_parked();
    assert_ne!(harness.state(cx), LinkState::Connected);
}

fn two_sessions() -> std::sync::Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER), session("web", WEB_FOLDER)]);
    takod
}

#[gpui::test]
fn cmd_k_opens_the_palette_and_closes_it(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    assert!(!is_open(&harness, cx));
    press(&harness, "cmd-k", cx);
    assert!(is_open(&harness, cx));
    press(&harness, "cmd-k", cx);
    assert!(!is_open(&harness, cx));
}

#[gpui::test]
fn the_palette_opens_the_window_again_after_cmd_w(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-w", cx);
    cx.update(shell::toggle_palette);
    cx.run_until_parked();
    assert!(is_open(&harness, cx));
}

#[gpui::test]
fn the_magnifier_and_the_menu_open_the_palette(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    harness.click("open-palette", cx);
    assert!(is_open(&harness, cx));
    press(&harness, "escape", cx);
    let in_the_view_menu = cx.update(|cx| {
        let menus = cx.get_menus().unwrap_or_default();
        let view = menus.into_iter().find(|menu| menu.name == "View");
        view.is_some_and(|menu| {
            menu.items.iter().any(|item| {
                matches!(item, gpui::OwnedMenuItem::Action { name, .. } if name == "Command palette")
            })
        })
    });
    assert!(in_the_view_menu);
    cx.update(shell::toggle_palette);
    cx.run_until_parked();
    assert!(is_open(&harness, cx));
}

#[gpui::test]
fn esc_clears_the_text_then_closes(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "notes", cx);
    press(&harness, "escape", cx);
    assert!(is_open(&harness, cx));
    assert_eq!(
        read_palette(&harness, cx, |palette, cx| palette.query(cx)),
        ""
    );
    press(&harness, "escape", cx);
    assert!(!is_open(&harness, cx));
}

#[gpui::test]
fn a_click_outside_closes_it_and_reaches_nothing_below(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, two_sessions(), true);
    press(&harness, "cmd-k", cx);
    harness.click("session-web", cx);
    assert!(!is_open(&harness, cx));
    assert_eq!(harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn the_composer_gets_its_focus_and_text_back(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    type_in_composer(&harness, "Add re", cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "x", cx);
    press(&harness, "escape escape", cx);
    type_text(&harness, "try", cx);
    assert_eq!(composer_text(&harness, cx), "Add retry");
}

#[gpui::test]
fn cmd_k_works_after_the_focused_composer_leaves_the_screen(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    type_in_composer(&harness, "Add re", cx);
    press(&harness, "cmd-n", cx);
    assert_eq!(harness.selection(cx), Selection::Home);
    press(&harness, "cmd-k", cx);
    assert!(is_open(&harness, cx));
}

#[gpui::test]
fn nothing_typed_lists_what_needs_you_then_sessions_then_actions(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![
        session("api", API_FOLDER),
        in_state("web", WEB_FOLDER, SessionState::NeedsYou),
    ]);
    let harness = Harness::start_with(cx, takod, true);
    press(&harness, "cmd-k", cx);
    assert_eq!(headings(&harness, cx), ["Needs you", "Sessions", "Actions"]);
    assert_eq!(titles(&harness, cx)[..3], ["web", "api", "New session"]);
}

#[gpui::test]
fn the_arrows_go_around_and_enter_opens_a_session(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, two_sessions(), true);
    press(&harness, "cmd-k", cx);
    assert_eq!(selected(&harness, cx).as_deref(), Some("api"));
    press(&harness, "up", cx);
    assert_eq!(selected(&harness, cx).as_deref(), Some("Stop all and quit"));
    press(&harness, "down down", cx);
    assert_eq!(selected(&harness, cx).as_deref(), Some("web"));
    press(&harness, "enter", cx);
    assert!(!is_open(&harness, cx));
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId("web".to_string()))
    );
}

#[gpui::test]
fn a_long_list_scrolls_to_the_selected_row(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    assert!(harness.is_on_screen("palette-scroll-bar", cx));
    assert!(!harness.is_on_screen("palette-page-repos", cx));
    press(&harness, "up", cx);
    assert!(harness.is_on_screen("palette-page-repos", cx));
    press(&harness, "down", cx);
    assert!(harness.is_on_screen("palette-action-New session", cx));
}

#[gpui::test]
fn typing_selects_the_first_row_and_enter_opens_a_page(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, two_sessions(), true);
    press(&harness, "cmd-k down", cx);
    type_text(&harness, "bots", cx);
    assert_eq!(selected(&harness, cx).as_deref(), Some("Go to Bots"));
    press(&harness, "enter", cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Bots));
}

#[gpui::test]
fn a_click_on_a_row_picks_it(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, two_sessions(), true);
    press(&harness, "cmd-k", cx);
    harness.click("palette-session-web", cx);
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId("web".to_string()))
    );
}

#[gpui::test]
fn an_action_runs_like_its_menu_item(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "theme", cx);
    assert_eq!(
        titles(&harness, cx)[..3],
        [
            "Appearance: Same as macOS",
            "Appearance: Light",
            "Appearance: Dark"
        ]
    );
    press(&harness, "down down enter", cx);
    assert!(!is_open(&harness, cx));
    assert_eq!(cx.update(|cx| appearance::chosen(cx)), Appearance::Dark);
    assert_eq!(harness.calls_to(method::SETTINGS_SET), 1);
}

fn action(harness: &Harness, title: &str, cx: &mut TestAppContext) -> Option<Row> {
    read_palette(harness, cx, |palette, _| {
        palette
            .groups()
            .iter()
            .flat_map(|group| &group.rows)
            .find(|row| row.title == title)
            .cloned()
    })
}

fn gray_reason(harness: &Harness, title: &str, cx: &mut TestAppContext) -> Option<String> {
    action(harness, title, cx)
        .filter(|row| row.waits)
        .and_then(|row| row.detail)
}

const ADD_A_FOLDER: &str = "Add a folder";
const STOP_ALL_ARMS: &str = "Stop all arms in this session";

#[gpui::test]
fn with_nothing_typed_actions_show_only_when_they_can_run(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    press(&harness, "cmd-k", cx);
    let listed = titles(&harness, cx);
    assert!(listed.contains(&ADD_A_FOLDER.to_string()));
    assert!(listed.contains(&STOP_ALL_ARMS.to_string()));
    press(&harness, "escape cmd-n cmd-k", cx);
    let listed = titles(&harness, cx);
    assert!(listed.contains(&ADD_A_FOLDER.to_string()));
    assert!(!listed.contains(&STOP_ALL_ARMS.to_string()));
    assert!(!listed.iter().any(|title| title.starts_with("Set mode")));
}

#[gpui::test]
fn a_gray_action_says_why_and_enter_does_nothing(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "stop all arms", cx);
    let reason = gray_reason(&harness, STOP_ALL_ARMS, cx);
    assert_eq!(reason.as_deref(), Some("No arm is running"));
    assert_eq!(selected(&harness, cx), None);
    let hints = read_palette(&harness, cx, |palette, _| palette.footer_hints());
    assert_eq!(hints, [labels::MOVE_HINT]);
    press(&harness, "enter", cx);
    assert!(is_open(&harness, cx));

    press(&harness, "down", cx);
    assert_eq!(
        selected(&harness, cx).as_deref(),
        Some("New session: “stop all arms”")
    );
}

#[gpui::test]
fn on_a_page_with_no_session_add_a_folder_is_gray(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    harness.click("page-notes", cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "add a folder", cx);
    let reason = gray_reason(&harness, ADD_A_FOLDER, cx);
    assert_eq!(reason.as_deref(), Some("Open a session first"));
}

#[gpui::test]
fn with_takod_down_a_session_action_waits_in_gray(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    lose_takod(&harness, cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "stop all arms", cx);
    let reason = gray_reason(&harness, STOP_ALL_ARMS, cx);
    assert_eq!(reason.as_deref(), Some("Waiting for takod…"));
}

#[gpui::test]
fn a_mode_the_agent_doesnt_offer_is_gray(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    press(&harness, "cmd-k", cx);
    let modes: Vec<String> = titles(&harness, cx)
        .into_iter()
        .filter(|title| title.starts_with("Set mode"))
        .collect();
    assert_eq!(modes, ["Set mode: Ask"]);

    type_text(&harness, "read only", cx);
    let reason = gray_reason(&harness, "Set mode: Read only", cx);
    assert_eq!(reason.as_deref(), Some("Claude Code doesn't offer it"));
}

#[gpui::test]
fn add_a_folder_works_on_the_new_session_page(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "add a folder", cx);
    press(&harness, "enter", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![PathBuf::from("/Users/example/repos/infra")]));
    cx.run_until_parked();
    let folders = harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace
                .new_session_view()
                .read(cx)
                .folder_names_and_branches()
        })
        .unwrap();
    assert_eq!(folders[0].0, "infra");
}

#[gpui::test]
fn set_mode_sets_the_sessions_mode(cx: &mut TestAppContext) {
    let mut agent = ready_agent("claude-code");
    agent["modes"] = json!(["read_only", "ask"]);
    let harness = open_api_session_with(vec![], vec![agent], cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "read only", cx);
    assert_eq!(
        selected(&harness, cx).as_deref(),
        Some("Set mode: Read only")
    );
    press(&harness, "enter", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_SET_MODE),
        [json!({"session": "api", "mode": "read_only"})]
    );
}

#[gpui::test]
fn add_a_folder_opens_the_folder_picker(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "add a folder", cx);
    press(&harness, "enter", cx);
    assert!(cx.did_prompt_for_paths());
}

#[gpui::test]
fn stop_all_from_the_palette_stops_idle_arms(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    assert!(!harness.is_on_screen("stop-all", cx));
    press(&harness, "cmd-k", cx);
    type_text(&harness, "stop all arms", cx);
    press(&harness, "enter", cx);
    assert_eq!(harness.calls_to(method::SESSION_STOP), 1);
}

#[gpui::test]
fn stop_all_from_the_palette_asks_first_in_a_turn(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "stop all arms", cx);
    press(&harness, "enter", cx);
    assert!(harness.is_on_screen("stop-all-question", cx));
    assert_eq!(harness.calls_to(method::SESSION_STOP), 0);
    harness.click("stop-all-confirm", cx);
    assert_eq!(harness.calls_to(method::SESSION_STOP), 1);
    assert!(!harness.is_on_screen("stop-all-question", cx));
}

#[gpui::test]
fn stop_all_from_the_palette_stops_at_once_with_no_turn(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "stop all arms", cx);
    press(&harness, "enter", cx);
    assert_eq!(harness.calls_to(method::SESSION_STOP), 1);
}

#[gpui::test]
fn a_new_session_state_keeps_the_selected_row(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, two_sessions(), true);
    press(&harness, "cmd-k down", cx);
    assert_eq!(selected(&harness, cx).as_deref(), Some("web"));
    change_state(&harness, "web", "needs_you", cx);
    assert_eq!(headings(&harness, cx)[0], "Needs you");
    assert_eq!(selected(&harness, cx).as_deref(), Some("web"));
}

#[gpui::test]
fn a_session_that_asks_says_what_it_asks(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", true)], cx);
    ask(&harness, asked_to_run("p1", "codex-1", json!([])), cx);
    press(&harness, "cmd-k", cx);
    let detail = read_palette(&harness, cx, |palette, _| {
        palette.selected_row().and_then(|row| row.detail.clone())
    });
    assert_eq!(detail.as_deref(), Some("codex-1 asks to run a command"));
}

#[gpui::test]
fn with_takod_down_the_rows_in_memory_still_work(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, two_sessions(), true);
    harness.click("session-api", cx);
    lose_takod(&harness, cx);
    press(&harness, "cmd-k", cx);
    assert!(!titles(&harness, cx).contains(&"Add a folder".to_string()));
    type_text(&harness, "web", cx);
    press(&harness, "enter", cx);
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId("web".to_string()))
    );
}

#[gpui::test]
fn a_repo_opens_a_session_in_its_folder(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, with_a_repo(), true);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "sync", cx);
    assert_eq!(headings(&harness, cx), ["Repos", "New session"]);
    press(&harness, "enter", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_OPEN),
        [json!({"folders": [SYNC_FOLDER]})]
    );
    assert!(!is_open(&harness, cx));
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId("opened-3".to_string()))
    );
    assert!(harness.is_on_screen("session-opened-3", cx));
}

#[gpui::test]
fn a_folder_that_is_gone_keeps_the_palette_open_with_the_error(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, with_a_repo(), true);
    harness.takod.fail_with(
        method::SESSION_OPEN,
        RpcError::bad_folder(std::path::Path::new(SYNC_FOLDER)),
    );
    press(&harness, "cmd-k", cx);
    type_text(&harness, "sync", cx);
    press(&harness, "enter", cx);
    assert!(is_open(&harness, cx));
    assert!(harness.is_on_screen("palette-error", cx));
    assert_eq!(
        error(&harness, cx),
        Some(format!(
            "tako can't open {SYNC_FOLDER}: the folder is gone."
        ))
    );
    assert_eq!(
        read_palette(&harness, cx, |palette, cx| palette.query(cx)),
        "sync"
    );
    type_text(&harness, "-", cx);
    assert_eq!(error(&harness, cx), None);
}

#[gpui::test]
fn repos_wait_while_takod_is_down(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, with_a_repo(), true);
    lose_takod(&harness, cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "sync", cx);
    assert_eq!(
        titles(&harness, cx),
        ["sync-service", "New session: “sync”", "Files in api"]
    );
    assert_eq!(selected(&harness, cx), None);
    press(&harness, "down enter", cx);
    harness.click("palette-repo-/Users/example/repos/sync-service", cx);
    assert!(is_open(&harness, cx));
    assert_eq!(harness.calls_to(method::SESSION_OPEN), 0);
}

#[gpui::test]
fn the_arrows_skip_rows_that_wait(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, with_a_repo(), true);
    lose_takod(&harness, cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "s", cx);
    let waiting = ["sync-service", "New session: “s”", "Files in api"];
    let running = titles(&harness, cx).len() - waiting.len();
    let first = selected(&harness, cx);
    for _ in 0..running {
        press(&harness, "down", cx);
        let now = selected(&harness, cx).unwrap();
        assert!(!waiting.contains(&now.as_str()));
    }
    assert_eq!(selected(&harness, cx), first);
}

#[gpui::test]
fn a_new_folder_in_a_session_loads_the_repos_again(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    let before = harness.calls_to(method::REPO_LIST);
    let mut changed = super::api_session(vec![]);
    changed["folders"] = json!([API_FOLDER, WEB_FOLDER]);
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(changed.clone()));
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::REPO_LIST), before + 1);
    harness
        .takod
        .notify_app(method::SESSION_CHANGED, Some(changed));
    cx.run_until_parked();
    assert_eq!(harness.calls_to(method::REPO_LIST), before + 1);
}

#[gpui::test]
fn a_task_starts_an_arm_in_the_session_on_screen_s_folder(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    assert_eq!(headings(&harness, cx), ["New session"]);
    assert!(harness.is_on_screen("palette-task-folder", cx));
    press(&harness, "enter", cx);
    assert!(!is_open(&harness, cx));
    assert_eq!(
        harness.takod.sent(method::SESSION_OPEN),
        [json!({"folders": [API_FOLDER], "model": null, "new": true})]
    );
}

#[gpui::test]
fn a_task_always_opens_a_new_session(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    start_a_task(&harness, cx);
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId(NEW_SESSION.to_string()))
    );
    assert!(harness.is_on_screen("session-api", cx));
    let started = started_arms(&harness);
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["prompt"], TASK);
    assert_eq!(started[0]["agent"], "claude-code");
    assert_eq!(started[0]["session"], NEW_SESSION);
    assert_eq!(composer_text(&harness, cx), "");
}

#[gpui::test]
fn with_no_session_on_screen_a_task_uses_the_newest_session_s_folder(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, two_sessions(), true);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    press(&harness, "enter", cx);
    assert_eq!(
        harness.takod.sent(method::SESSION_OPEN),
        [json!({"folders": [API_FOLDER], "model": null, "new": true})]
    );
}

#[gpui::test]
fn a_canceled_folder_picker_keeps_the_text(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    press(&harness, "tab", cx);
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert!(is_open(&harness, cx));
    assert_eq!(
        read_palette(&harness, cx, |palette, cx| palette.query(cx)),
        TASK
    );
    press(&harness, "tab", cx);
    assert!(cx.did_prompt_for_paths());
}

#[gpui::test]
fn a_task_that_cant_start_waits_in_the_composer(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![listed_arm("codex-1", "codex", false)], cx);
    refuse_new_arms(&harness);
    start_a_task(&harness, cx);
    assert_eq!(composer_text(&harness, cx), TASK);
    assert!(composer_error(&harness, cx));
    press(&harness, "cmd-n", cx);
    harness.click("session-opened-2", cx);
    assert_eq!(composer_text(&harness, cx), TASK);
}

#[gpui::test]
fn text_you_typed_while_a_task_starts_stays_above_it(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    refuse_new_arms(&harness);
    type_in_composer(&harness, "Add retry", cx);
    harness
        .window(cx)
        .update(cx, |workspace, window, cx| {
            workspace.session_view().update(cx, |view, cx| {
                let session = SessionId("api".to_string());
                view.start_task(session, TASK.to_string(), None, window, cx)
            })
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(composer_text(&harness, cx), format!("Add retry\n\n{TASK}"));
}

#[gpui::test]
fn a_task_leaves_your_unsent_text_in_its_own_session(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    type_in_composer(&harness, "Add retry", cx);
    start_a_task(&harness, cx);
    assert_eq!(started_arms(&harness).len(), 1);
    assert_eq!(composer_text(&harness, cx), "");
    show_the_api_session(&harness, cx);
    assert_eq!(composer_text(&harness, cx), "Add retry");
}

#[gpui::test]
fn with_no_agent_ready_the_task_waits_in_the_composer(cx: &mut TestAppContext) {
    let harness = open_api_session_with(vec![], vec![], cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    press(&harness, "enter", cx);
    assert!(started_arms(&harness).is_empty());
    assert_eq!(composer_text(&harness, cx), TASK);
    assert!(composer_error(&harness, cx));
}

#[gpui::test]
fn a_double_enter_opens_one_session(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    press(&harness, "enter enter", cx);
    assert_eq!(harness.calls_to(method::SESSION_OPEN), 1);
    assert_eq!(started_arms(&harness).len(), 1);
}

#[gpui::test]
fn related_sessions_sit_under_the_task(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("sync", SYNC_FOLDER)]);
    let harness = Harness::start_with(cx, takod, true);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "the sync writes twice", cx);
    assert_eq!(headings(&harness, cx), ["New session", "Related"]);
    press(&harness, "down enter", cx);
    assert_eq!(
        harness.selection(cx),
        Selection::Session(SessionId("sync".to_string()))
    );
    assert!(started_arms(&harness).is_empty());
}

#[gpui::test]
fn a_new_session_waits_while_takod_is_down(cx: &mut TestAppContext) {
    let harness = open_api_session(vec![], cx);
    lose_takod(&harness, cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    assert_eq!(selected(&harness, cx), None);
    press(&harness, "enter", cx);
    assert!(is_open(&harness, cx));
    assert_eq!(harness.calls_to(method::SESSION_OPEN), 0);
}

#[gpui::test]
fn tab_and_a_click_on_the_card_keep_you_typing(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "bo", cx);
    press(&harness, "tab", cx);
    harness.click("palette-footer", cx);
    type_text(&harness, "ts", cx);
    assert_eq!(
        read_palette(&harness, cx, |palette, cx| palette.query(cx)),
        "bots"
    );
    press(&harness, "enter", cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Bots));
}
