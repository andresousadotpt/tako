use std::time::Duration;

use tako_protocol::RpcError;
use tako_protocol::terminal::CantStartShellData;
use tako_protocol::types::StopReason;

use super::super::terminal::{got_nothing, typed, wait_for_text};
use super::menu::right_click_in_the_text;
use super::narrow::{NARROW, WIDE};
use super::shells::{shows_a_shell, with_a_shell};
use super::*;
use crate::editor::menu::NewTerminalHere;
use crate::editor::question::Leaving;

const NET: &str = "lib/net.ts";
const MINE: &str = "one\nmine two\nthree\n";
const OPENED: &str = "one\ntwo\nthree\n";

fn with_an_open_file(cx: &mut TestAppContext) -> Repo {
    cx.executor().allow_parking();
    let repo = Repo::with_two_files(cx);
    repo.harness.connector.set_output("1", "api % ");
    repo.click("path-0-0", cx);
    repo
}

#[gpui::test]
fn a_new_task_says_which_file_is_open(cx: &mut TestAppContext) {
    let repo = with_an_open_file(cx);
    repo.click("new-arm-chip", cx);
    super::super::type_in_composer(&repo.harness, "Make it faster", cx);
    repo.click("send-button", cx);
    let sent = repo.harness.takod.sent(method::ARM_START);
    assert_eq!(sent[0]["prompt"], "Make it faster");
    assert_eq!(sent[0]["open_file"], NET);
}

fn asking_about_unsaved_text(cx: &mut TestAppContext) -> Repo {
    let repo = with_an_open_file(cx);
    repo.type_text("mine ", cx);
    new_terminal_here(&repo, cx);
    assert_eq!(repo.asks_about(cx), [NET]);
    assert!(folders_of_new_terminals(&repo).is_empty());
    repo
}

fn new_terminal_here(repo: &Repo, cx: &mut TestAppContext) {
    right_click_in_the_text(repo, cx);
    repo.click("editor-new-terminal", cx);
    assert!(!repo.sees("editor-menu", cx));
}

fn folders_of_new_terminals(repo: &Repo) -> Vec<Value> {
    let opened = repo.harness.takod.sent(method::TERMINAL_OPEN);
    opened
        .into_iter()
        .map(|params| params["start"]["folder"].clone())
        .collect()
}

fn the_keys_go_to_the_new_shell(repo: &Repo, cx: &mut TestAppContext) {
    wait_for_text(&repo.harness, "api %", cx);
    assert!(!repo.sees("editor", cx));
    repo.type_text("ls", cx);
    assert_eq!(typed(&repo.harness, 2), "ls");
}

fn the_file_stays_with_its_text(repo: &Repo, cx: &mut TestAppContext) {
    assert!(repo.sees("editor", cx));
    assert_eq!(repo.text(cx).as_deref(), Some(MINE));
    assert_eq!(repo.unsaved(cx), [NET]);
    assert!(folders_of_new_terminals(repo).is_empty());
    assert!(!shows_a_shell(repo, cx));
}

#[gpui::test]
fn it_closes_the_file_and_shows_a_shell_at_the_root_of_its_worktree(cx: &mut TestAppContext) {
    let repo = with_an_open_file(cx);
    new_terminal_here(&repo, cx);
    assert!(repo.asks_about(cx).is_empty());
    assert_eq!(folders_of_new_terminals(&repo), [json!(repo.worktree)]);
    let opened = repo.harness.takod.sent(method::TERMINAL_OPEN);
    assert_eq!(opened[0]["session"], "api");
    the_keys_go_to_the_new_shell(&repo, cx);
}

#[gpui::test]
fn a_file_in_the_sessions_folder_starts_it_there(cx: &mut TestAppContext) {
    let repo = with_an_open_file(cx);
    let path = repo.folder.join("lib/api.ts");
    fs::write(&path, "api\n").unwrap();
    repo.open_path(path, cx);
    new_terminal_here(&repo, cx);
    assert_eq!(folders_of_new_terminals(&repo), [json!(repo.folder)]);
}

#[gpui::test]
fn the_row_is_off_for_a_file_outside_the_folders(cx: &mut TestAppContext) {
    let repo = with_an_open_file(cx);
    let outside = repo.root.join("library.ts");
    fs::write(&outside, "library\n").unwrap();
    repo.open_path(outside, cx);
    assert!(repo.sees("read-only", cx));
    right_click_in_the_text(&repo, cx);
    repo.click("editor-new-terminal", cx);
    assert!(repo.sees("editor-menu", cx));
    assert!(folders_of_new_terminals(&repo).is_empty());
}

#[gpui::test]
fn cancel_keeps_the_file_and_opens_nothing(cx: &mut TestAppContext) {
    let repo = asking_about_unsaved_text(cx);
    repo.click("cancel-leaving", cx);
    the_file_stays_with_its_text(&repo, cx);
    new_terminal_here(&repo, cx);
    repo.press("escape", cx);
    the_file_stays_with_its_text(&repo, cx);
    assert_eq!(repo.on_disk(NET), OPENED);
}

#[gpui::test]
fn save_writes_the_text_and_then_shows_the_shell(cx: &mut TestAppContext) {
    let repo = asking_about_unsaved_text(cx);
    repo.click("save-and-leave", cx);
    assert_eq!(repo.on_disk(NET), MINE);
    assert_eq!(folders_of_new_terminals(&repo), [json!(repo.worktree)]);
    the_keys_go_to_the_new_shell(&repo, cx);
}

#[gpui::test]
fn without_saving_the_file_on_disk_stays_as_it_was(cx: &mut TestAppContext) {
    let repo = asking_about_unsaved_text(cx);
    repo.click("dont-save", cx);
    assert_eq!(repo.on_disk(NET), OPENED);
    assert!(repo.unsaved(cx).is_empty());
    assert_eq!(folders_of_new_terminals(&repo), [json!(repo.worktree)]);
    the_keys_go_to_the_new_shell(&repo, cx);
}

#[gpui::test]
fn a_save_that_fails_keeps_the_file_and_opens_nothing(cx: &mut TestAppContext) {
    let repo = asking_about_unsaved_text(cx);
    let folder = repo.worktree.join("lib");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    repo.click("save-and-leave", cx);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(repo.sees("save-failed", cx));
    the_file_stays_with_its_text(&repo, cx);
    assert_eq!(repo.on_disk(NET), OPENED);
}

#[gpui::test]
fn a_change_by_an_arm_while_it_asks_stops_the_save(cx: &mut TestAppContext) {
    let repo = asking_about_unsaved_text(cx);
    fs::write(repo.file(NET), "from the Writer\n").unwrap();
    repo.click("save-and-leave", cx);
    assert!(repo.sees("disk-banner", cx));
    the_file_stays_with_its_text(&repo, cx);
    assert_eq!(repo.on_disk(NET), "from the Writer\n");
}

#[gpui::test]
fn a_delete_by_an_arm_while_it_asks_stops_the_save(cx: &mut TestAppContext) {
    let repo = asking_about_unsaved_text(cx);
    fs::remove_file(repo.file(NET)).unwrap();
    repo.click("save-and-leave", cx);
    assert!(repo.sees("disk-banner", cx));
    the_file_stays_with_its_text(&repo, cx);
    assert!(!repo.file(NET).exists());
}

#[gpui::test]
fn save_makes_the_file_again_when_you_already_see_the_delete(cx: &mut TestAppContext) {
    let repo = asking_about_unsaved_text(cx);
    fs::remove_file(repo.file(NET)).unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(repo.asks_about(cx), [NET]);
    assert!(repo.sees("disk-banner", cx));
    repo.click("save-and-leave", cx);
    assert_eq!(repo.on_disk(NET), MINE);
    assert_eq!(folders_of_new_terminals(&repo), [json!(repo.worktree)]);
    the_keys_go_to_the_new_shell(&repo, cx);
}

#[gpui::test]
fn a_deleted_file_you_dont_save_still_opens_the_shell(cx: &mut TestAppContext) {
    let repo = asking_about_unsaved_text(cx);
    fs::remove_file(repo.file(NET)).unwrap();
    repo.click("dont-save", cx);
    assert!(!repo.file(NET).exists());
    assert_eq!(folders_of_new_terminals(&repo), [json!(repo.worktree)]);
    the_keys_go_to_the_new_shell(&repo, cx);
}

#[gpui::test]
fn nothing_opens_when_you_went_to_another_session(cx: &mut TestAppContext) {
    let repo = with_an_open_file(cx);
    let editor = repo.editor(cx);
    let file = cx.read_entity(&editor, |editor, _| {
        editor.shown_file().unwrap().key.clone()
    });
    let here = NewTerminalHere {
        file,
        folder: repo.worktree.clone(),
    };
    repo.click("session-web", cx);
    repo.harness
        .window(cx)
        .update(cx, |workspace, window, cx| {
            workspace.leave(Leaving::EditorForATerminal(here), window, cx)
        })
        .unwrap();
    cx.run_until_parked();
    assert!(folders_of_new_terminals(&repo).is_empty());
    repo.click("session-api", cx);
    assert!(repo.sees("editor", cx));
}

#[gpui::test]
fn a_narrow_window_shows_the_shell_too(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let repo = Repo::with_two_files(cx);
    repo.harness.connector.set_output("1", "api % ");
    repo.resize(NARROW, cx);
    repo.click("path-0-0", cx);
    new_terminal_here(&repo, cx);
    the_keys_go_to_the_new_shell(&repo, cx);
    assert!(repo.sees("terminal-tab-button", cx));
}

#[gpui::test]
fn a_window_that_got_narrow_shows_the_shell_too(cx: &mut TestAppContext) {
    let repo = with_an_open_file(cx);
    repo.resize(WIDE, cx);
    repo.resize(NARROW, cx);
    new_terminal_here(&repo, cx);
    the_keys_go_to_the_new_shell(&repo, cx);
}

#[gpui::test]
fn a_shell_that_cant_start_says_why_at_once(cx: &mut TestAppContext) {
    let repo = with_an_open_file(cx);
    let error = RpcError::cant_start_shell(CantStartShellData {
        command: PathBuf::from("/bin/zsh"),
        reason: "permission denied".to_string(),
    });
    repo.harness.takod.fail_with(method::TERMINAL_OPEN, error);
    new_terminal_here(&repo, cx);
    assert!(repo.sees("failed-start", cx));
    repo.click("terminal-ask", cx);
    let asked = repo.harness.takod.sent(method::ERROR_ASK).pop().unwrap();
    assert_eq!(asked["source"]["folder"], json!(repo.worktree));
    assert_eq!(
        asked["shown"]["message"],
        "Can't start /bin/zsh: permission denied."
    );
}

#[gpui::test]
fn every_other_error_shows_at_once(cx: &mut TestAppContext) {
    let repo = with_an_open_file(cx);
    let errors = [
        RpcError::too_many_terminals(50),
        RpcError::bad_folder(&repo.worktree),
        RpcError::draining(StopReason::StopAll),
        RpcError::not_found("session", "api"),
    ];
    for error in errors {
        repo.harness
            .takod
            .fail_with(method::TERMINAL_OPEN, error.clone());
        new_terminal_here(&repo, cx);
        assert!(!repo.sees("editor", cx), "{error}");
        assert!(repo.sees("terminal-notice", cx), "{error}");
        repo.open_path(repo.file(NET), cx);
    }
}

#[gpui::test]
fn the_keys_never_go_to_a_shell_that_was_already_there(cx: &mut TestAppContext) {
    let repo = with_a_shell(cx);
    repo.harness.connector.set_output("1", "old % ");
    repo.click("path-0-0", cx);
    let error = RpcError::too_many_terminals(50);
    repo.harness.takod.fail_with(method::TERMINAL_OPEN, error);
    new_terminal_here(&repo, cx);
    assert!(repo.sees("terminal-notice", cx));
    wait_for_text(&repo.harness, "old %", cx);
    repo.type_text("ls", cx);
    assert!(got_nothing(&repo.harness));
}
