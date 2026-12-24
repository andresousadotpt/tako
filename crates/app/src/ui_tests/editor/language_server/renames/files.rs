use super::*;

const BACKOFF: &str = "lib/backoff.ts";

#[gpui::test]
fn a_file_that_moves_keeps_its_text_and_its_place_in_the_editor(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    let mut moved = repo.rename_edits(NET, cx);
    moved.path = repo.file(BACKOFF);
    moved.rename_from = Some(repo.file(NET));
    let poll = repo.rename_edits(POLL, cx);
    repo.answers_with(vec![moved, poll]);
    repo.type_the_new_name("pause", cx);
    let preview = repo.preview(cx).unwrap();
    let title = "Rename sleep to pause  5 places in 2 files\nlib/net.ts → lib/backoff.ts  Renamed";
    assert!(preview.starts_with(title), "{preview}");
    repo.press("cmd-enter", cx);
    assert_eq!(repo.on_disk(BACKOFF), renamed(NET_TEXT));
    assert!(!repo.file(NET).exists());
    assert_eq!(repo.text(cx).unwrap(), renamed(NET_TEXT));
    assert!(repo.sees("editor-text", cx));
    assert_eq!(repo.status(cx).as_deref(), Some("Renamed in 2 files"));
    repo.press("cmd-z", cx);
    assert_eq!(repo.on_disk(NET), NET_TEXT);
    assert!(!repo.file(BACKOFF).exists());
    assert_eq!(repo.on_disk(POLL), POLL_TEXT);
    assert_eq!(repo.text(cx).unwrap(), NET_TEXT);
}

#[gpui::test]
fn unsaved_text_in_a_file_that_moves_stays_unsaved(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    repo.press("cmd-right left", cx);
    repo.type_text("1", cx);
    repo.press("left left left left left left", cx);
    repo.wait_for_the_answers(cx);
    let yours = repo.text(cx).unwrap();
    let mut moved = repo.rename_edits(NET, cx);
    moved.path = repo.file(BACKOFF);
    moved.rename_from = Some(repo.file(NET));
    repo.answers_with(vec![moved]);
    repo.type_the_new_name("pause", cx);
    repo.press("cmd-enter", cx);
    assert_eq!(repo.on_disk(BACKOFF), NET_TEXT);
    assert_eq!(repo.text(cx).unwrap(), renamed(&yours));
    assert_eq!(repo.unsaved(cx), [BACKOFF]);
}

#[gpui::test]
fn a_new_file_never_goes_over_a_file(cx: &mut TestAppContext) {
    let repo = Repo::with_a_name_in_three_files(cx);
    let new = FileEdits {
        path: repo.file(BACKOFF),
        base: EditBase::Create,
        rename_from: None,
        edits: vec![SpanEdit {
            span: TextSpan::default(),
            text: "new()\n".to_string(),
        }],
    };
    let net = repo.rename_edits(NET, cx);
    repo.answers_with(vec![net, new]);
    repo.type_the_new_name("pause", cx);
    let preview = repo.preview(cx).unwrap();
    assert!(preview.contains("lib/backoff.ts  New file\n+new()"));
    fs::write(repo.file(BACKOFF), "theirs\n").unwrap();
    repo.press("cmd-enter", cx);
    assert_eq!(repo.on_disk(BACKOFF), "theirs\n");
    assert_eq!(repo.on_disk(NET), NET_TEXT);
    fs::remove_file(repo.file(BACKOFF)).unwrap();
    repo.wait_for_the_answers(cx);
    repo.press("cmd-enter", cx);
    assert_eq!(repo.on_disk(BACKOFF), "new()\n");
    repo.press("cmd-z", cx);
    assert!(!repo.file(BACKOFF).exists());
    assert_eq!(repo.on_disk(NET), NET_TEXT);
}
