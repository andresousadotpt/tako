use super::*;

const UNDO_BUTTON: &str = BUTTON;

impl Repo {
    fn after_a_rename_in(&self, paths: &[&str], cx: &mut TestAppContext) {
        self.previews_a_rename_in(paths, cx);
        self.press("cmd-enter", cx);
        assert!(!self.sees(PREVIEW, cx));
    }

    fn texts_on_disk(&self) -> [String; 3] {
        THREE_FILES.map(|path| self.on_disk(path))
    }
}

const BEFORE: [&str; 3] = [TIME_TEXT, NET_TEXT, POLL_TEXT];

fn after() -> [String; 3] {
    BEFORE.map(renamed)
}

#[gpui::test]
fn cmd_z_takes_back_the_whole_rename(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.after_a_rename_in(&THREE_FILES, cx);
    assert_eq!(repo.texts_on_disk(), after());
    repo.press("cmd-z", cx);
    assert_eq!(repo.texts_on_disk(), BEFORE);
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    assert_eq!(repo.unsaved(cx), Vec::<String>::new());
}

#[gpui::test]
fn the_status_line_and_the_menu_undo_a_rename_too(cx: &mut TestAppContext) {
    for undo in ["status", "menu"] {
        let repo = Repo::with_a_name_in_three_files(cx);
        repo.after_a_rename_in(&THREE_FILES, cx);
        if undo == "status" {
            repo.click(UNDO_BUTTON, cx);
        } else {
            crate::ui_tests::editor::menu::right_click_in_the_text(&repo, cx);
            repo.click("editor-undo-rename", cx);
        }
        assert_eq!(repo.texts_on_disk(), BEFORE, "{undo}");
    }
}

#[gpui::test]
fn undo_after_you_typed_first_takes_back_what_you_typed(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.after_a_rename_in(&THREE_FILES, cx);
    repo.type_text("7", cx);
    repo.press("cmd-z", cx);
    assert_eq!(repo.texts_on_disk(), after());
    assert_eq!(repo.text(cx).unwrap(), renamed(NET_TEXT));
    repo.press("cmd-z", cx);
    assert_eq!(repo.texts_on_disk(), BEFORE);
}

#[gpui::test]
fn after_an_arm_changed_a_file_undo_changes_nothing_and_names_it(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.after_a_rename_in(&THREE_FILES, cx);
    fs::write(repo.file(POLL), "from the Writer\n").unwrap();
    repo.press("cmd-z", cx);
    let [time, net, poll] = repo.texts_on_disk();
    assert_eq!([time, net], [renamed(TIME_TEXT), renamed(NET_TEXT)]);
    assert_eq!(poll, "from the Writer\n");
    assert_eq!(repo.text(cx).unwrap(), renamed(NET_TEXT));
    let says = "tako can't undo the rename: lib/poll.ts changed since. Nothing changed.";
    assert_eq!(repo.status(cx).as_deref(), Some(says));
}

#[gpui::test]
fn undo_leaves_text_you_typed_in_another_file(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.click("path-0-2", cx);
    repo.click("path-0-1", cx);
    repo.press("cmd-down up cmd-right left left left left left left", cx);
    repo.after_a_rename_in(&THREE_FILES, cx);
    repo.click("path-0-2", cx);
    repo.type_text("mine ", cx);
    repo.click("path-0-1", cx);
    let inode = repo.inode(POLL);
    repo.press("cmd-z", cx);
    assert_eq!(repo.texts_on_disk(), after());
    assert_eq!(repo.inode(POLL), inode);
    let says = "tako can't undo the rename: lib/time.ts changed since. Nothing changed.";
    assert_eq!(repo.status(cx).as_deref(), Some(says));
}

#[gpui::test]
fn undo_and_redo_never_stop_at_half_a_rename(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.type_text("x", cx);
    repo.press("cmd-s", cx);
    let saved = repo.text(cx).unwrap();
    repo.press("backspace cmd-s", cx);
    repo.wait_for_the_answers(cx);
    repo.after_a_rename_in(&THREE_FILES, cx);
    repo.press("cmd-z", cx);
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    repo.press("cmd-z", cx);
    assert_eq!(repo.text(cx).unwrap(), saved);
    repo.press("shift-cmd-z", cx);
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    repo.press("shift-cmd-z", cx);
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    let others = [repo.on_disk(TIME), repo.on_disk(POLL)];
    assert_eq!(others, [TIME_TEXT, POLL_TEXT]);
}

#[gpui::test]
fn undo_rename_has_nothing_to_do_before_a_rename(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    crate::ui_tests::editor::menu::right_click_in_the_text(&repo, cx);
    repo.click("editor-undo-rename", cx);
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    repo.press("escape", cx);
    assert_eq!(
        repo.why_it_waits("Undo rename", cx).as_deref(),
        Some("No rename to undo")
    );
}
