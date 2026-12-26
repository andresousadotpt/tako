use std::path::PathBuf;

use tako_protocol::scratch::{CantSaveThereData, WhyNotThere};

use super::*;
use crate::ui_tests::failed_arm::notify;

const SAVE: &str = "save-as-a-folder";
const GRAY: &str = "save-as-a-folder-waits";
const WHY: &str = "folder-not-saved";
const NEW_FOLDER: &str = "/w/code/btree";

fn info_with(arm: &Value) -> Value {
    let mut info = api_session(vec![arm.clone()]);
    info["folders"] = json!([SCRATCH]);
    info["scratch"] = json!(SCRATCH);
    info["repos"] = json!([{"repo": SCRATCH_ID, "folder": SCRATCH}]);
    info
}

fn open_the_files_tab(cx: &mut TestAppContext) -> Harness {
    let harness = open_with(&scratch(&one_file("added", 0)), &[SCRATCH], cx);
    harness.click("files-tab", cx);
    harness
}

fn pick(to: Option<&str>, cx: &mut TestAppContext) {
    cx.simulate_new_path_selection(|_| to.map(PathBuf::from));
    cx.run_until_parked();
}

fn shell_in(folder: &str) -> Value {
    json!({"session": "api", "terminals": [{
        "terminal": "1",
        "session": "api",
        "folder": folder,
        "arm": null,
        "title": "zsh",
        "program": null,
        "exit": null,
    }]})
}

#[gpui::test]
fn the_button_saves_to_the_place_you_pick(cx: &mut TestAppContext) {
    let harness = open_the_files_tab(cx);
    harness.click(SAVE, cx);
    assert!(cx.did_prompt_for_new_path());
    assert!(harness.is_on_screen(GRAY, cx));
    assert_eq!(harness.calls_to(method::SCRATCH_SAVE_AS), 0);

    pick(Some(NEW_FOLDER), cx);
    assert_eq!(
        harness.takod.sent(method::SCRATCH_SAVE_AS),
        [json!({"session": "api", "to": NEW_FOLDER})]
    );
    assert!(!harness.is_on_screen(WHY, cx));
}

#[gpui::test]
fn cancel_in_the_save_panel_saves_nothing(cx: &mut TestAppContext) {
    let harness = open_the_files_tab(cx);
    harness.click(SAVE, cx);
    pick(None, cx);
    assert_eq!(harness.calls_to(method::SCRATCH_SAVE_AS), 0);
    assert!(harness.is_on_screen(SAVE, cx));
}

#[gpui::test]
fn a_place_that_cant_be_used_says_why_until_you_close_it(cx: &mut TestAppContext) {
    let harness = open_the_files_tab(cx);
    let data = CantSaveThereData {
        to: PathBuf::from(NEW_FOLDER),
        why: WhyNotThere::NotEmpty,
    };
    let takod = &harness.takod;
    takod.fail_with(method::SCRATCH_SAVE_AS, RpcError::cant_save_there(data));
    harness.click(SAVE, cx);
    pick(Some(NEW_FOLDER), cx);
    assert!(harness.is_on_screen(WHY, cx));
    assert!(harness.is_on_screen(SAVE, cx));
    harness.click("close-folder-not-saved", cx);
    assert!(!harness.is_on_screen(WHY, cx));
}

#[gpui::test]
fn the_button_is_gray_while_an_arm_works(cx: &mut TestAppContext) {
    let harness = open_the_files_tab(cx);
    let mut attached = listed_arm("writer", "claude-code", false);
    attached["state"] = json!("attached");
    let busy = [listed_arm("writer", "claude-code", true), attached];
    for arm in &busy {
        notify(&harness, method::SESSION_CHANGED, info_with(arm), cx);
        assert!(harness.is_on_screen(GRAY, cx), "{arm}");
        assert!(!harness.is_on_screen(SAVE, cx), "{arm}");
    }
    let free = listed_arm("writer", "claude-code", false);
    notify(&harness, method::SESSION_CHANGED, info_with(&free), cx);
    assert!(harness.is_on_screen(SAVE, cx));
}

#[gpui::test]
fn the_button_is_gray_while_a_shell_runs_there(cx: &mut TestAppContext) {
    let harness = open_the_files_tab(cx);
    let changed = method::TERMINAL_CHANGED;
    notify(&harness, changed, shell_in(SCRATCH), cx);
    assert!(harness.is_on_screen(GRAY, cx));
    notify(&harness, changed, shell_in(API_FOLDER), cx);
    assert!(harness.is_on_screen(SAVE, cx));
}
