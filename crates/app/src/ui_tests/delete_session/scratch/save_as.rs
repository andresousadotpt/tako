use tako_protocol::scratch::{CantSaveThereData, WhyNotThere};

use super::*;
use crate::ui_tests::failed_arm::notify;

const SAVE: &str = "save-instead-of-delete";
const DIALOG: &str = "delete-session-question";
const NEW_FOLDER: &str = "/Users/example/code/btree";

fn session_in(folder: &str, scratch: &Value) -> Value {
    let mut info = info("running", false);
    info["folders"] = json!([folder]);
    info["scratch"] = scratch.clone();
    info["repos"] = json!([]);
    info["arms"] = json!([]);
    info
}

fn asked(cx: &mut TestAppContext) -> Harness {
    let harness = start(cx);
    let shown = session_in(SCRATCH, &json!(SCRATCH));
    harness.takod.set_reply(method::SESSION_GET, shown);
    would_lose_two_files(&harness.takod);
    harness.delete_from_the_menu(cx);
    harness
}

fn save_to(to: Option<&str>, harness: &Harness, cx: &mut TestAppContext) {
    harness.click(SAVE, cx);
    cx.simulate_new_path_selection(|_| to.map(PathBuf::from));
    cx.run_until_parked();
}

#[gpui::test]
fn a_save_keeps_the_session(cx: &mut TestAppContext) {
    let harness = asked(cx);
    let asked = harness.deletes_sent().len();
    save_to(Some(NEW_FOLDER), &harness, cx);
    assert_eq!(
        harness.takod.sent(method::SCRATCH_SAVE_AS),
        [json!({"session": "api", "to": NEW_FOLDER})]
    );
    let saved = session_in(NEW_FOLDER, &json!(null));
    notify(&harness, method::SESSION_CHANGED, saved, cx);
    assert!(!harness.is_on_screen(DIALOG, cx));
    assert!(harness.is_on_screen("session-api", cx));
    assert_eq!(harness.deletes_sent().len(), asked);
}

#[gpui::test]
fn nothing_is_deleted_while_you_pick_a_place(cx: &mut TestAppContext) {
    let harness = asked(cx);
    let asked = harness.deletes_sent().len();
    harness.click(SAVE, cx);
    assert!(harness.is_on_screen("save-instead-of-delete-waits", cx));
    assert!(harness.is_on_screen("delete-session-confirm-waits", cx));
    assert!(!harness.is_on_screen("delete-session-confirm", cx));
    harness
        .window(cx)
        .update(cx, |workspace, window, cx| {
            let deleting = workspace.deleting().clone();
            deleting.update(cx, |delete, cx| delete.confirm(window, cx));
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(harness.deletes_sent().len(), asked);

    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();
    assert!(harness.is_on_screen(DIALOG, cx));
    assert!(harness.is_on_screen("delete-session-confirm", cx));
    assert_eq!(harness.calls_to(method::SCRATCH_SAVE_AS), 0);
}

#[gpui::test]
fn a_failed_save_says_why_in_the_question(cx: &mut TestAppContext) {
    let harness = asked(cx);
    let data = CantSaveThereData {
        to: PathBuf::from(NEW_FOLDER),
        why: WhyNotThere::NotEmpty,
    };
    let takod = &harness.takod;
    takod.fail_with(method::SCRATCH_SAVE_AS, RpcError::cant_save_there(data));
    save_to(Some(NEW_FOLDER), &harness, cx);
    assert!(harness.is_on_screen(DIALOG, cx));
    assert!(harness.is_on_screen("folder-not-saved", cx));
    harness.click("delete-session-keep", cx);
    harness.click("session-api", cx);
    assert!(!harness.is_on_screen("folder-not-saved", cx));
}
