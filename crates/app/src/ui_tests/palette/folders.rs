use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::json;
use tako_protocol::method;
use tako_testkit::FakeTakod;

use super::super::{API_FOLDER, Harness, WEB_FOLDER, session};
use super::{
    SYNC_FOLDER, TASK, error, headings, is_open, press, read_palette, selected, titles, type_text,
};

const INFRA_FOLDER: &str = "/Users/example/repos/infra";

fn takod_with(folders: &[&str]) -> Arc<FakeTakod> {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("web", WEB_FOLDER), session("api", API_FOLDER)]);
    let repos: Vec<_> = folders
        .iter()
        .map(|folder| json!({"repo": format!("example.com{folder}"), "folders": [folder]}))
        .collect();
    takod.set_reply(method::REPO_LIST, json!({"repos": repos}));
    takod
}

fn type_a_task(cx: &mut TestAppContext) -> Harness {
    let folders = [API_FOLDER, WEB_FOLDER, INFRA_FOLDER];
    let harness = Harness::start_with(cx, takod_with(&folders), true);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    harness
}

fn query(harness: &Harness, cx: &mut TestAppContext) -> String {
    read_palette(harness, cx, |palette, cx| palette.query(cx))
}

fn hints(harness: &Harness, cx: &mut TestAppContext) -> Vec<&'static str> {
    read_palette(harness, cx, |palette, _| palette.footer_hints())
}

fn chip(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    read_palette(harness, cx, |palette, _| {
        palette.selected_row().and_then(|row| row.detail.clone())
    })
}

fn opened_folders(harness: &Harness) -> Vec<serde_json::Value> {
    harness
        .takod
        .sent(method::SESSION_OPEN)
        .into_iter()
        .map(|params| params["folders"].clone())
        .collect()
}

#[gpui::test]
fn tab_lists_your_folders_with_the_chip_s_folder_selected(cx: &mut TestAppContext) {
    let harness = type_a_task(cx);
    assert_eq!(chip(&harness, cx).as_deref(), Some("in web"));
    assert!(harness.is_on_screen("palette-task-keys", cx));
    press(&harness, "tab", cx);
    assert_eq!(headings(&harness, cx), [format!("Folder for “{TASK}”")]);
    assert_eq!(titles(&harness, cx), ["No folder", "api", "web", "infra"]);
    assert_eq!(selected(&harness, cx).as_deref(), Some("web"));
    assert_eq!(query(&harness, cx), "");
    assert_eq!(hints(&harness, cx), ["↑↓ move", "↵ pick", "Esc back"]);
}

#[gpui::test]
fn enter_picks_a_folder_and_keeps_your_text(cx: &mut TestAppContext) {
    let harness = type_a_task(cx);
    press(&harness, "tab", cx);
    type_text(&harness, "inf", cx);
    assert_eq!(titles(&harness, cx), ["infra"]);
    press(&harness, "enter", cx);
    assert_eq!(query(&harness, cx), TASK);
    assert_eq!(chip(&harness, cx).as_deref(), Some("in infra"));
    assert_eq!(hints(&harness, cx), ["↑↓ move", "↵ start"]);
    assert_eq!(harness.calls_to(method::SESSION_OPEN), 0);
    press(&harness, "enter", cx);
    assert_eq!(opened_folders(&harness), [json!([INFRA_FOLDER])]);
    assert!(!is_open(&harness, cx));
}

#[gpui::test]
fn a_click_on_a_folder_picks_it(cx: &mut TestAppContext) {
    let harness = type_a_task(cx);
    press(&harness, "tab", cx);
    harness.click("palette-folder-/Users/example/repos/infra", cx);
    assert_eq!(chip(&harness, cx).as_deref(), Some("in infra"));
}

#[gpui::test]
fn esc_goes_back_with_your_text_and_the_same_folder(cx: &mut TestAppContext) {
    let harness = type_a_task(cx);
    press(&harness, "tab", cx);
    type_text(&harness, "inf", cx);
    press(&harness, "escape", cx);
    assert!(is_open(&harness, cx));
    assert_eq!(chip(&harness, cx).as_deref(), Some("in web"));
    type_text(&harness, "!", cx);
    assert_eq!(query(&harness, cx), format!("{TASK}!"));
}

#[gpui::test]
fn with_no_match_the_footer_says_only_how_to_go_back(cx: &mut TestAppContext) {
    let harness = type_a_task(cx);
    press(&harness, "tab", cx);
    type_text(&harness, "mobile", cx);
    assert!(harness.is_on_screen("palette-note", cx));
    assert_eq!(hints(&harness, cx), ["Esc back"]);
    press(&harness, "down enter tab", cx);
    assert_eq!(query(&harness, cx), "mobile");
    press(&harness, "escape", cx);
    assert_eq!(query(&harness, cx), TASK);
}

#[gpui::test]
fn tab_works_only_on_the_new_session_row(cx: &mut TestAppContext) {
    let harness = type_a_task(cx);
    press(&harness, "escape", cx);
    type_text(&harness, "bots", cx);
    press(&harness, "tab", cx);
    assert_eq!(selected(&harness, cx).as_deref(), Some("Go to Bots"));
    press(&harness, "up tab", cx);
    assert_eq!(headings(&harness, cx), ["Folder for “bots”"]);
    press(&harness, "enter", cx);
    assert_eq!(
        selected(&harness, cx).as_deref(),
        Some("New session: “bots”")
    );
}

#[gpui::test]
fn a_long_list_scrolls_to_the_chip_s_folder(cx: &mut TestAppContext) {
    let many: Vec<String> = (0..30).map(|index| format!("/srv/repo-{index}")).collect();
    let folders: Vec<&str> = many
        .iter()
        .map(String::as_str)
        .chain([WEB_FOLDER])
        .collect();
    let harness = Harness::start_with(cx, takod_with(&folders), true);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    press(&harness, "tab", cx);
    assert!(harness.is_on_screen("palette-folder-/Users/example/repos/web", cx));
    assert!(!harness.is_on_screen("palette-folder-/srv/repo-0", cx));
}

#[gpui::test]
fn with_no_session_a_task_starts_with_no_folder(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    assert_eq!(chip(&harness, cx).as_deref(), Some("No folder"));
    assert_eq!(hints(&harness, cx), ["↑↓ move", "↵ start"]);
    press(&harness, "enter", cx);
    assert!(!cx.did_prompt_for_paths());
    assert_eq!(opened_folders(&harness), [json!([])]);
    assert!(!is_open(&harness, cx));
}

#[gpui::test]
fn you_can_pick_no_folder_from_the_list(cx: &mut TestAppContext) {
    let harness = type_a_task(cx);
    press(&harness, "tab", cx);
    harness.click("palette-no-folder", cx);
    assert_eq!(chip(&harness, cx).as_deref(), Some("No folder"));
    press(&harness, "tab", cx);
    assert_eq!(selected(&harness, cx).as_deref(), Some("No folder"));
    press(&harness, "enter enter", cx);
    assert_eq!(opened_folders(&harness), [json!([])]);
}

#[gpui::test]
fn with_no_session_the_folder_picker_only_fills_the_chip(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    press(&harness, "tab", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![SYNC_FOLDER.into()]));
    cx.run_until_parked();
    assert!(is_open(&harness, cx));
    assert_eq!(harness.calls_to(method::SESSION_OPEN), 0);
    assert_eq!(chip(&harness, cx).as_deref(), Some("in sync-service"));
    assert_eq!(hints(&harness, cx), ["↑↓ move", "↵ start"]);
    press(&harness, "enter", cx);
    assert_eq!(opened_folders(&harness), [json!([SYNC_FOLDER])]);
    assert!(!is_open(&harness, cx));
}

#[gpui::test]
fn with_no_known_folder_tab_opens_the_folder_picker(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, TASK, cx);
    assert!(harness.is_on_screen("palette-task-keys", cx));
    press(&harness, "tab", cx);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![SYNC_FOLDER.into()]));
    cx.run_until_parked();
    assert_eq!(headings(&harness, cx), ["New session"]);
    assert_eq!(query(&harness, cx), TASK);
    assert_eq!(chip(&harness, cx).as_deref(), Some("in sync-service"));
    assert_eq!(error(&harness, cx), None);
    assert_eq!(harness.calls_to(method::SESSION_OPEN), 0);
}

#[gpui::test]
fn tab_on_another_row_opens_no_folder_picker(cx: &mut TestAppContext) {
    let harness = Harness::start(cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, "bots", cx);
    press(&harness, "tab", cx);
    assert_eq!(selected(&harness, cx).as_deref(), Some("Go to Bots"));
    assert!(!cx.did_prompt_for_paths());
}
