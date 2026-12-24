use super::*;

const TITLE: &str = "Rename sleep to pause  5 places in 3 files";

impl Repo {
    fn with_unsaved_text(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_name_in_three_files(cx);
        repo.press("cmd-up", cx);
        repo.click("path-0-2", cx);
        repo.click("path-0-1", cx);
        repo.press("down down cmd-right left", cx);
        repo.type_text("1", cx);
        repo.press("left left left left left left", cx);
        repo.wait_for_the_answers(cx);
        repo
    }

    fn nothing_is_written(&self) {
        let texts = THREE_FILES.map(|path| self.on_disk(path));
        assert_eq!(texts, [TIME_TEXT, NET_TEXT, POLL_TEXT]);
    }
}

#[gpui::test]
fn a_rename_changes_an_unsaved_a_saved_and_a_closed_file(cx: &mut TestAppContext) {
    let repo = Repo::with_unsaved_text(cx);
    let yours = NET_TEXT.replace("200", "2001");
    assert_eq!(repo.text(cx).unwrap(), yours);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    let preview = repo.preview(cx).unwrap();
    assert!(preview.starts_with(TITLE), "{preview}");
    assert!(preview.contains("lib/net.ts  Stays unsaved\n"), "{preview}");
    assert!(preview.contains("+await pause(2001)"), "{preview}");
    repo.nothing_is_written();
    repo.click("apply-edits", cx);
    assert!(!repo.sees(PREVIEW, cx));
    assert_eq!(repo.text(cx).unwrap(), renamed(&yours));
    assert_eq!(repo.unsaved(cx), [NET]);
    assert_eq!(repo.on_disk(NET), NET_TEXT);
    assert_eq!(repo.on_disk(TIME), renamed(TIME_TEXT));
    assert_eq!(repo.on_disk(POLL), renamed(POLL_TEXT));
    assert_eq!(repo.open_text(TIME, cx).unwrap(), renamed(TIME_TEXT));
    assert_eq!(repo.open_text(POLL, cx), None);
    assert_eq!(repo.status(cx).as_deref(), Some("Renamed in 3 files"));
}

#[gpui::test]
fn a_saved_file_is_saved_again(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    repo.press("cmd-enter", cx);
    assert_eq!(repo.on_disk(NET), renamed(NET_TEXT));
    assert_eq!(repo.unsaved(cx), Vec::<String>::new());
    repo.type_text("9", cx);
    repo.press("cmd-s", cx);
    assert!(!repo.sees("disk-banner", cx));
    assert!(repo.on_disk(NET).contains('9'));
}

#[gpui::test]
fn cancel_and_esc_change_nothing(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    for leave in ["escape", "cancel"] {
        repo.previews_a_rename_in(&THREE_FILES, cx);
        if leave == "escape" {
            repo.press("escape", cx);
        } else {
            repo.click("cancel-edits", cx);
        }
        assert!(!repo.sees(PREVIEW, cx), "{leave}");
        repo.nothing_is_written();
        assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    }
}

#[gpui::test]
fn a_file_that_changes_before_apply_stops_it_and_shows_a_new_preview(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    let theirs = format!("{POLL_TEXT}sleep(6)\n");
    fs::write(repo.file(POLL), &theirs).unwrap();
    repo.renames_in(&THREE_FILES, cx);
    repo.press_and_wait("cmd-enter", cx);
    assert_eq!(repo.on_disk(TIME), TIME_TEXT);
    assert_eq!(repo.on_disk(NET), NET_TEXT);
    assert_eq!(repo.on_disk(POLL), theirs);
    let title = "Rename sleep to pause  6 places in 3 files";
    assert_eq!(
        repo.head_of_the_preview(cx),
        [title, "poll.ts changed. Look again."]
    );
    assert!(repo.preview(cx).unwrap().contains("+pause(6)"));
    repo.press_and_wait("cmd-enter", cx);
    assert!(!repo.sees(PREVIEW, cx));
    assert_eq!(repo.on_disk(POLL), renamed(&theirs));
    assert_eq!(repo.on_disk(TIME), renamed(TIME_TEXT));
}

#[gpui::test]
fn an_open_file_that_changed_on_disk_stops_it_too(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    let theirs = format!("{NET_TEXT}more()\n");
    fs::write(repo.file(NET), &theirs).unwrap();
    repo.press("cmd-enter", cx);
    assert_eq!(repo.on_disk(NET), theirs);
    assert_eq!(repo.on_disk(TIME), TIME_TEXT);
    assert_eq!(repo.on_disk(POLL), POLL_TEXT);
}

#[gpui::test]
fn a_text_that_changes_during_the_writes_puts_every_file_back(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    repo.press_at_once(&["cmd-enter"], cx);
    while repo.on_disk(POLL) == POLL_TEXT {
        assert!(cx.executor().tick(), "nothing was written");
    }
    let editor = repo.editor(cx);
    let text = cx.read_entity(&editor, |editor, _| {
        editor.shown_file().unwrap().text.clone()
    });
    let window = repo.harness.window(cx);
    window
        .update(cx, |_, window, cx| {
            text.update(cx, |text, cx| text.insert("mine", window, cx));
        })
        .unwrap();
    cx.run_until_parked();
    repo.nothing_is_written();
    assert!(repo.text(cx).unwrap().contains("mine"));
}

#[gpui::test]
fn a_write_that_fails_puts_every_file_back(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    fs::set_permissions(repo.file(POLL), PermissionsExt::from_mode(0o444)).unwrap();
    repo.press("cmd-enter", cx);
    repo.nothing_is_written();
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
    let preview = repo.preview(cx).unwrap();
    let shown: Vec<&str> = preview.lines().take(4).collect();
    let why = "tako can't save poll.ts: permission denied.";
    assert_eq!(shown, [TITLE, why, "Nothing changed.", POLL]);
    repo.click("ask-about-edits", cx);
    let asked = &repo.sent(method::ERROR_ASK)[0];
    assert_eq!(asked["shown"]["message"], why);
    assert_eq!(
        asked["source"],
        json!({"kind": "file", "path": repo.file(POLL)})
    );
    fs::set_permissions(repo.file(POLL), PermissionsExt::from_mode(0o644)).unwrap();
    repo.click("try-the-edits-again", cx);
    assert_eq!(repo.on_disk(POLL), renamed(POLL_TEXT));
}

#[gpui::test]
fn while_an_arm_works_here_apply_waits(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    repo.writer_works(true, cx);
    assert_eq!(
        repo.head_of_the_preview(cx),
        [TITLE, "writer is working here."]
    );
    assert!(!repo.sees("apply-edits", cx));
    repo.press("cmd-enter", cx);
    repo.nothing_is_written();
    repo.click("wait-for-the-arm", cx);
    assert_eq!(repo.head_of_the_preview(cx), [TITLE, "Waiting for writer…"]);
    let theirs = format!("{POLL_TEXT}sleep(6)\n");
    fs::write(repo.file(POLL), &theirs).unwrap();
    repo.renames_in(&THREE_FILES, cx);
    repo.writer_works(false, cx);
    repo.wait_for_the_answers(cx);
    let title = "Rename sleep to pause  6 places in 3 files";
    assert_eq!(repo.head_of_the_preview(cx)[0], title);
    assert_eq!(repo.on_disk(POLL), theirs);
    repo.click("apply-edits", cx);
    assert_eq!(repo.on_disk(POLL), renamed(&theirs));
}

#[gpui::test]
fn an_arm_that_starts_its_turn_as_you_apply_stops_it(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    let editor = repo.editor(cx);
    let turn = editor.update(cx, |editor, _| {
        let file = editor.shown_file().unwrap();
        file.turn.clone().try_lock_owned().unwrap()
    });
    repo.press("cmd-enter", cx);
    repo.writer_works(true, cx);
    drop(turn);
    cx.run_until_parked();
    repo.nothing_is_written();
    assert_eq!(
        repo.head_of_the_preview(cx),
        [TITLE, "writer is working here."]
    );
}

#[gpui::test]
fn another_file_with_unsaved_text_that_takod_doesnt_know_stops_it(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.renames_in(&THREE_FILES, cx);
    let path = repo.file("Cargo.toml");
    fs::write(&path, "sleep = 1\n").unwrap();
    repo.open_path(path, cx);
    repo.type_text("mine ", cx);
    repo.open_path(repo.file(NET), cx);
    let mut files: Vec<FileEdits> = THREE_FILES
        .iter()
        .map(|path| repo.rename_edits(path, cx))
        .collect();
    files.push(FileEdits {
        path: repo.file("Cargo.toml"),
        base: hash_of("sleep = 1\n"),
        rename_from: None,
        edits: Vec::new(),
    });
    repo.answers_with(files);
    repo.type_the_new_name("pause", cx);
    let says = "Cargo.toml changes too, and has unsaved text.\nSave it first, then rename.";
    assert_eq!(repo.field(cx), Some(format!("pause\n{says}")));
    repo.nothing_is_written();
}

#[gpui::test]
fn the_preview_goes_when_you_open_another_file(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    repo.open_path(repo.file(TIME), cx);
    assert!(!repo.sees(PREVIEW, cx));
    assert!(repo.sees("editor-text", cx));
    repo.open_path(repo.file(NET), cx);
    assert!(!repo.sees(PREVIEW, cx));
    repo.nothing_is_written();
}

#[gpui::test]
fn the_preview_waits_while_you_look_at_another_session(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.previews_a_rename_in(&THREE_FILES, cx);
    repo.click("session-web", cx);
    assert!(!repo.sees(PREVIEW, cx));
    repo.click("session-api", cx);
    assert!(repo.sees(PREVIEW, cx));
}
