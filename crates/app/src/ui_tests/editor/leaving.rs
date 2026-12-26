use tako_protocol::{RpcError, code};

use super::*;
use crate::editor::question::Leaving;
use crate::shortcut::fake::FakeHost;
use crate::ui_tests::buttons;
use crate::ui_tests::shortcut::{give_tako_shortcuts, press_the_shortcut, use_another_app};

fn quit(repo: &Repo, cx: &mut TestAppContext) {
    repo.press("cmd-q", cx);
}

fn with_unsaved_text(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.type_text("mine ", cx);
    repo
}

fn window_is_open(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| crate::shell::window(cx)).is_some()
}

#[gpui::test]
fn closing_a_clean_editor_brings_back_the_thread_then_closes_the_window(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.press("cmd-w", cx);
    assert!(!repo.sees("editor", cx));
    assert!(window_is_open(cx));
    repo.press("cmd-w", cx);
    assert!(!window_is_open(cx));
}

#[gpui::test]
fn closing_the_editor_asks_about_its_file_only(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.click("path-0-1", cx);
    repo.type_text("mine ", cx);
    repo.press("cmd-w", cx);
    assert_eq!(repo.asks_about(cx), ["lib/time.ts"]);
    repo.click("cancel-leaving", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("mine sleep\n"));
    repo.press("cmd-w", cx);
    repo.click("dont-save", cx);
    assert!(!repo.sees("editor", cx));
    assert_eq!(repo.unsaved(cx), ["lib/net.ts"]);
    assert_eq!(repo.on_disk("lib/time.ts"), "sleep\n");
}

#[gpui::test]
fn enter_presses_the_button_with_the_focus_and_saves_nothing_else(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    let before = repo.on_disk("lib/net.ts");
    repo.press("cmd-w", cx);
    buttons::press(&repo.harness, "tab tab enter", cx);
    assert!(repo.sees("editor", cx));
    assert_eq!(repo.on_disk("lib/net.ts"), before);
    repo.press("cmd-w enter", cx);
    assert!(!repo.sees("editor", cx));
    assert_eq!(repo.on_disk("lib/net.ts"), "one\nmine two\nthree\n");
}

#[gpui::test]
fn saving_from_the_question_closes_the_editor(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.press("cmd-w", cx);
    repo.click("save-and-leave", cx);
    assert_eq!(repo.on_disk("lib/net.ts"), "one\nmine two\nthree\n");
    assert!(!repo.sees("editor", cx));
    assert!(window_is_open(cx));
}

#[gpui::test]
fn quitting_lists_every_unsaved_file_and_saves_them(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.click("path-0-1", cx);
    repo.type_text("mine ", cx);
    quit(&repo, cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts", "lib/time.ts"]);
    assert_eq!(repo.harness.quits.get(), 0);
    repo.click("save-and-leave", cx);
    assert_eq!(repo.on_disk("lib/net.ts"), "one\nmine two\nthree\n");
    assert_eq!(repo.on_disk("lib/time.ts"), "mine sleep\n");
    assert_eq!(repo.harness.quits.get(), 1);
}

#[gpui::test]
fn quitting_from_the_panel_asks_about_unsaved_files(cx: &mut TestAppContext) {
    let host = std::rc::Rc::new(FakeHost::default());
    give_tako_shortcuts(&host, cx);
    let repo = with_unsaved_text(cx);
    use_another_app(&repo.harness, cx);
    press_the_shortcut(&host, cx);
    let panel = cx
        .update(|cx| crate::shell::panel(cx))
        .expect("the panel isn't open");
    cx.simulate_keystrokes(panel.into(), "cmd-q");
    cx.run_until_parked();
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
    assert_eq!(repo.harness.quits.get(), 0);
    assert!(cx.update(|cx| crate::shell::panel(cx)).is_none());
}

#[gpui::test]
fn cancel_and_escape_keep_the_app_open(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    quit(&repo, cx);
    repo.click("cancel-leaving", cx);
    quit(&repo, cx);
    repo.press("escape", cx);
    assert_eq!(repo.asks_about(cx), Vec::<String>::new());
    assert_eq!(repo.harness.quits.get(), 0);
    repo.type_text("still ", cx);
    let text = "one\nmine still two\nthree\n";
    assert_eq!(repo.text(cx).as_deref(), Some(text));
}

#[gpui::test]
fn quitting_without_saving_leaves_the_file(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    quit(&repo, cx);
    repo.click("dont-save", cx);
    assert_eq!(repo.harness.quits.get(), 1);
    assert_eq!(repo.on_disk("lib/net.ts"), "one\ntwo\nthree\n");
}

#[gpui::test]
fn a_save_that_fails_stops_the_quit_and_shows_the_file(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    fs::write(repo.file("lib/net.ts"), "from the Writer\n").unwrap();
    repo.click("path-0-1", cx);
    repo.type_text("mine ", cx);
    quit(&repo, cx);
    repo.click("save-and-leave", cx);
    assert_eq!(repo.harness.quits.get(), 0);
    assert!(repo.sees("disk-banner", cx));
    assert_eq!(repo.text(cx).as_deref(), Some("one\nmine two\nthree\n"));
    assert_eq!(repo.on_disk("lib/net.ts"), "from the Writer\n");
    assert_eq!(repo.on_disk("lib/time.ts"), "mine sleep\n");
}

#[gpui::test]
fn stop_all_and_quit_asks_before_it_stops_anything(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    cx.update(crate::shell::stop_all_and_quit);
    cx.run_until_parked();
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
    assert_eq!(repo.harness.calls_to(method::STOP_ALL), 0);
    repo.click("dont-save", cx);
    assert_eq!(repo.harness.calls_to(method::STOP_ALL), 1);
    assert_eq!(repo.harness.quits.get(), 1);
}

#[gpui::test]
fn the_red_button_asks_too(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    let window = repo.harness.window(cx);
    let closes = VisualTestContext::from_window(window.into(), cx).simulate_close();
    cx.run_until_parked();
    assert!(!closes);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
    repo.click("dont-save", cx);
    assert!(!window_is_open(cx));
}

#[gpui::test]
fn another_session_keeps_the_unsaved_text_and_the_quit_still_asks(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    let web = info("web", Path::new("/Users/example/repos/web"), &repo.root);
    repo.harness.takod.set_reply(method::SESSION_GET, web);
    repo.click("session-web", cx);
    assert!(!repo.sees("editor", cx));
    quit(&repo, cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
    repo.click("cancel-leaving", cx);
    repo.click("session-api", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("one\nmine two\nthree\n"));
}

fn delete(repo: &Repo, cx: &mut TestAppContext) {
    repo.harness
        .window(cx)
        .update(cx, |workspace, window, cx| {
            workspace.delete_session(SessionId("api".to_string()), window, cx)
        })
        .unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn a_delete_that_fails_keeps_the_unsaved_text(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    let error = RpcError::new(code::INTERNAL_ERROR, "git failed");
    repo.harness.takod.fail_with(method::SESSION_DELETE, error);
    delete(&repo, cx);
    repo.click("dont-save", cx);
    assert_eq!(repo.harness.calls_to(method::SESSION_DELETE), 1);
    assert_eq!(repo.unsaved(cx), ["lib/net.ts"]);
    repo.press("escape", cx);
    repo.click("session-api", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("one\nmine two\nthree\n"));
}

#[gpui::test]
fn deleting_a_session_asks_about_its_unsaved_text_first(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    delete(&repo, cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
    assert_eq!(repo.harness.calls_to(method::SESSION_DELETE), 0);
    repo.click("cancel-leaving", cx);
    delete(&repo, cx);
    repo.click("dont-save", cx);
    assert_eq!(repo.harness.calls_to(method::SESSION_DELETE), 1);
    assert_eq!(repo.harness.selection(cx), Selection::Home);
    assert_eq!(repo.unsaved(cx), Vec::<String>::new());
}

#[gpui::test]
fn the_composer_still_works_next_to_the_editor(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    type_in_composer(&repo.harness, "Add retry.", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("one\nmine two\nthree\n"));
    repo.press("cmd-w", cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
}

#[gpui::test]
fn the_close_button_closes_the_file_and_keeps_the_window(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.click("close-editor", cx);
    assert!(!repo.sees("editor", cx));
    assert!(repo.sees("transcript", cx));
    repo.click("path-0-0", cx);
    repo.click("expand-editor", cx);
    repo.click("close-editor", cx);
    assert!(!repo.sees("editor", cx));
    assert!(repo.sees("transcript", cx));
}

#[gpui::test]
fn the_close_button_asks_about_unsaved_text_first(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.type_text("mine ", cx);
    repo.click("close-editor", cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
    assert!(repo.sees("editor", cx));
    assert_eq!(repo.on_disk("lib/net.ts"), "one\ntwo\nthree\n");
}

#[gpui::test]
fn a_file_that_cant_open_has_a_close_button_too(cx: &mut TestAppContext) {
    let repo = Repo::open(&[("gone.ts", None)], cx);
    repo.click("path-0-0", cx);
    assert!(repo.sees("cant-open", cx));
    repo.click("close-editor", cx);
    assert!(!repo.sees("editor", cx));
}

fn in_a_scratch_folder(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_two_files(cx);
    let mut info = info("api", &repo.worktree, &repo.worktree);
    info["scratch"] = json!(repo.worktree);
    info["arms"][0]["worktree"] = json!(null);
    let changed = method::SESSION_CHANGED;
    repo.harness.takod.notify_app(changed, Some(info));
    cx.run_until_parked();
    repo.click("path-0-0", cx);
    repo
}

fn save_the_scratch_folder(repo: &Repo, cx: &mut TestAppContext) {
    let window = repo.harness.window(cx);
    window
        .update(cx, |workspace, window, cx| {
            let session = SessionId("api".to_string());
            workspace.leave(Leaving::ScratchFolder(session), window, cx);
        })
        .unwrap();
    cx.run_until_parked();
}

fn pick(to: Option<&str>, cx: &mut TestAppContext) {
    cx.simulate_new_path_selection(|_| to.map(PathBuf::from));
    cx.run_until_parked();
}

#[gpui::test]
fn a_saved_scratch_folder_asks_about_unsaved_text_first(cx: &mut TestAppContext) {
    let repo = in_a_scratch_folder(cx);
    repo.type_text("mine ", cx);
    save_the_scratch_folder(&repo, cx);
    assert_eq!(repo.asks_about(cx), ["lib/net.ts"]);
    assert!(!cx.did_prompt_for_new_path());
    repo.click("dont-save", cx);

    pick(None, cx);
    assert_eq!(repo.unsaved(cx), ["lib/net.ts"]);
    assert!(repo.sees("editor", cx));

    save_the_scratch_folder(&repo, cx);
    repo.click("dont-save", cx);
    pick(Some("/w/code/btree"), cx);
    assert_eq!(repo.unsaved(cx), Vec::<String>::new());
    assert!(!repo.sees("editor", cx));
}

#[gpui::test]
fn text_you_type_during_a_save_stays_open(cx: &mut TestAppContext) {
    let repo = in_a_scratch_folder(cx);
    repo.click("path-0-1", cx);
    save_the_scratch_folder(&repo, cx);
    repo.type_text("mine ", cx);
    pick(Some("/w/code/btree"), cx);
    assert_eq!(repo.unsaved(cx), ["lib/time.ts"]);
    let editor = repo.editor(cx);
    let kept = cx.read_entity(&editor, |editor, _| editor.kept_files());
    assert_eq!(kept, [repo.file("lib/time.ts")]);
}
