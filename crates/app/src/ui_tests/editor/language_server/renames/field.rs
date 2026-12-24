use super::*;

const HINTS: &str = "↵ preview · esc cancel";

fn refused(repo: &Repo, asked: &'static str, message: &str) {
    let error = RpcError::cant_make_edit(CantEditReason::Refused, &repo.file(NET), message);
    repo.harness.takod.fail_with(asked, error);
}

#[gpui::test]
fn f2_opens_a_field_with_the_name_selected(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.press_and_wait("f2", cx);
    let field = |name: &str| Some(format!("{name}\n{HINTS}"));
    assert_eq!(repo.field(cx), field("sleep"));
    repo.type_text("pause", cx);
    assert_eq!(repo.field(cx), field("pause"));
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    let asked = &repo.sent(CAN_RENAME)[0];
    assert_eq!(asked["at"], json!({"line": 2, "column": 10}));
}

#[gpui::test]
fn esc_and_a_click_outside_close_the_field(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.press_and_wait("f2", cx);
    repo.press("escape", cx);
    assert!(!repo.sees(FIELD, cx));
    repo.type_text("1", cx);
    assert_ne!(repo.text(cx).unwrap(), NET_TEXT);
    repo.press("cmd-z", cx);
    repo.press_and_wait("f2", cx);
    let import = repo.place_of("import", cx);
    repo.mouse(cx, |window| {
        window.simulate_click(import, Modifiers::default());
    });
    assert!(!repo.sees(FIELD, cx));
    assert_eq!(repo.sent(MAKE_EDITS), Vec::<Value>::new());
}

#[gpui::test]
fn the_same_name_changes_nothing(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.press_and_wait("f2", cx);
    repo.press_and_wait("enter", cx);
    assert!(!repo.sees(FIELD, cx));
    assert_eq!(repo.sent(MAKE_EDITS), Vec::<Value>::new());
}

#[gpui::test]
fn a_name_that_takod_refuses_stays_in_the_field_with_the_reason(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    refused(&repo, MAKE_EDITS, "“a b” isn't a name.");
    repo.type_the_new_name("a b", cx);
    let says = "a b\n“a b” isn't a name.";
    assert_eq!(repo.field(cx).as_deref(), Some(says));
    repo.type_text("c", cx);
    assert_eq!(repo.field(cx), Some(format!("a bc\n{HINTS}")));
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
}

#[gpui::test]
fn what_cant_be_renamed_says_why_over_the_line(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    refused(&repo, CAN_RENAME, "There's no name here.");
    repo.press_and_wait("f2", cx);
    let says = "You can't rename this\nThere's no name here.";
    assert_eq!(repo.reason(cx).as_deref(), Some(says));
    assert!(!repo.sees(FIELD, cx));
}

#[gpui::test]
fn with_no_server_rename_says_so(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    let off = changed(
        server(&repo.worktree, "typescript", "off"),
        "reason",
        "your_choice",
    );
    repo.server_is(off, cx);
    repo.press_and_wait("f2", cx);
    let none = "No language server is running";
    assert_eq!(repo.reason(cx).as_deref(), Some(none));
    assert_eq!(repo.sent(CAN_RENAME), Vec::<Value>::new());
}

#[gpui::test]
fn a_rename_in_one_file_applies_at_once_and_stays_unsaved(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.renames_in(&[NET], cx);
    repo.type_the_new_name("pause", cx);
    assert!(!repo.sees(PREVIEW, cx));
    assert!(!repo.sees(FIELD, cx));
    assert_eq!(repo.text(cx).unwrap(), renamed(NET_TEXT));
    assert_eq!(repo.on_disk(NET), NET_TEXT);
    let says = "Renamed in 2 places · ⌘Z undoes it";
    assert_eq!(repo.status(cx).as_deref(), Some(says));
    repo.press("cmd-z", cx);
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
}

#[gpui::test]
fn rename_is_in_the_menu_and_the_palette(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.type_in_the_palette("Rename", cx);
    repo.press_and_wait("enter", cx);
    assert!(repo.sees(FIELD, cx));
    repo.press("escape", cx);
    crate::ui_tests::editor::menu::right_click_in_the_text(&repo, cx);
    repo.click("editor-rename", cx);
    repo.wait_for_the_answers(cx);
    assert!(repo.sees(FIELD, cx));
}
