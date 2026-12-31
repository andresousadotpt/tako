use tako_protocol::meaning::Meaning;

use super::*;

#[gpui::test]
fn the_page_lists_your_notes_and_opens_the_first(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    assert!(notes.shows("notes-list", cx));
    assert!(notes.shows("note-2026-12-27-merge", cx));
    assert!(notes.shows("note-pane", cx));
    assert!(notes.shows("note-text", cx));
    assert!(!notes.shows("note-editor", cx));
    assert_eq!(notes.shown_note(cx).as_deref(), Some(KEYS));
    assert_eq!(notes.text(cx), format!("Text of {KEYS}\n"));
}

#[gpui::test]
fn a_click_and_the_arrow_keys_open_a_note(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.click("note-2026-12-27-merge", cx);
    assert_eq!(notes.shown_note(cx).as_deref(), Some(MERGE));
    notes.press("down", cx);
    assert_eq!(notes.shown_note(cx).as_deref(), Some(OAUTH));
    notes.press("down", cx);
    assert_eq!(notes.shown_note(cx).as_deref(), Some(OAUTH));
    notes.press("up up", cx);
    assert_eq!(notes.shown_note(cx).as_deref(), Some(KEYS));
    notes.press("enter", cx);
    assert!(notes.shows("note-editor", cx));
}

#[gpui::test]
fn with_no_notes_the_page_says_how_to_make_one(cx: &mut TestAppContext) {
    let notes = Notes::open_with(|_| Vec::new(), |_| {}, cx);
    assert!(notes.shows("no-notes-yet", cx));
    assert!(!notes.shows("notes-by-all", cx));
    notes.click("make-the-first-note", cx);
    assert!(notes.shows("note-editor", cx));
    assert!(notes.sent(method::NOTE_CREATE).is_empty());
}

#[gpui::test]
fn the_search_asks_takod_and_says_when_nothing_matches(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.harness.takod.set_reply(
        method::NOTE_LIST,
        json!({"notes": [], "matches": 0, "matches_without_filters": 0, "total": 3}),
    );
    notes.click("search-notes", cx);
    notes.type_text("zebra", cx);
    notes.asked_for("zebra", method::NOTE_LIST);
    assert!(notes.shows("no-note-matches", cx));
    let all = three_notes(&notes.folder);
    notes
        .harness
        .takod
        .set_reply(method::NOTE_LIST, listed(&all));
    notes.click("clear-the-search", cx);
    assert_eq!(notes.last(method::NOTE_LIST)["query"], "");
    assert!(notes.shows("note-2026-12-27-merge", cx));
    assert!(!notes.shows("no-note-matches", cx));
}

#[gpui::test]
fn the_filters_ask_takod(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.click("notes-by-bots", cx);
    assert_eq!(notes.last(method::NOTE_LIST)["by"], "bot");
    notes.click("notes-by-all", cx);
    assert_eq!(notes.last(method::NOTE_LIST)["by"], Value::Null);

    notes.click("filter-by-repo", cx);
    assert!(notes.shows("pick-menu", cx));
    notes.click("pick-web", cx);
    assert!(!notes.shows("pick-menu", cx));
    let about = json!({"kind": "repo", "repo": WEB});
    assert_eq!(notes.last(method::NOTE_LIST)["about"], about);

    notes.click("filter-by-area", cx);
    notes.press("down down enter", cx);
    assert_ne!(notes.last(method::NOTE_LIST)["area"], Value::Null);
}

#[gpui::test]
fn esc_closes_a_filter_and_changes_nothing(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let asked = notes.sent(method::NOTE_LIST).len();
    notes.click("filter-by-repo", cx);
    notes.press("escape", cx);
    assert!(!notes.shows("pick-menu", cx));
    assert_eq!(notes.sent(method::NOTE_LIST).len(), asked);
}

#[gpui::test]
fn the_list_follows_the_notes_on_disk(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let two = three_notes(&notes.folder)[..2].to_vec();
    notes
        .harness
        .takod
        .set_reply(method::NOTE_LIST, listed(&two));
    notes.harness.takod.notify_app(method::NOTE_CHANGED, None);
    cx.run_until_parked();
    assert!(!notes.shows("note-2026-12-14-oauth", cx));
    assert!(notes.shows("note-2026-12-27-merge", cx));
}

#[gpui::test]
fn a_list_that_fails_offers_to_try_again(cx: &mut TestAppContext) {
    let fail = |takod: &FakeTakod| {
        let error = RpcError::new(code::INTERNAL_ERROR, "Permission denied (os error 13)");
        takod.fail_with(method::NOTE_LIST, error);
    };
    let notes = Notes::open_with(three_notes, fail, cx);
    assert!(notes.shows("cant-list-notes", cx));
    assert!(notes.shows("ask-about-notes", cx));
    let all = three_notes(&notes.folder);
    notes
        .harness
        .takod
        .set_reply(method::NOTE_LIST, listed(&all));
    notes.click("list-notes-again", cx);
    assert!(!notes.shows("cant-list-notes", cx));
    assert!(notes.shows("note-2026-12-27-merge", cx));
}

#[gpui::test]
fn backspace_deletes_the_note_and_undo_brings_it_back(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let two = three_notes(&notes.folder)[1..].to_vec();
    let deleted = json!({"deleted": ".trash/2026-12-29/2026-12-28-keys"});
    notes.harness.takod.set_reply(method::NOTE_DELETE, &deleted);
    notes.click("note-2026-12-28-keys", cx);
    notes
        .harness
        .takod
        .set_reply(method::NOTE_LIST, listed(&two));
    notes.press("backspace", cx);
    assert_eq!(notes.last(method::NOTE_DELETE), json!({"note": KEYS}));
    assert!(notes.shows("deleted-note", cx));
    assert!(!notes.shows("note-2026-12-28-keys", cx));

    let all = three_notes(&notes.folder);
    notes.harness.takod.set_reply(method::NOTE_RESTORE, &all[0]);
    notes
        .harness
        .takod
        .set_reply(method::NOTE_LIST, listed(&all));
    notes.click("undo-delete", cx);
    assert_eq!(notes.last(method::NOTE_RESTORE), deleted);
    assert!(!notes.shows("deleted-note", cx));
    assert!(notes.shows("note-2026-12-28-keys", cx));
}

#[gpui::test]
fn the_deleted_row_goes_away_when_you_leave_the_page(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let two = three_notes(&notes.folder)[1..].to_vec();
    let deleted = json!({"deleted": ".trash/2026-12-29/2026-12-28-keys"});
    notes.harness.takod.set_reply(method::NOTE_DELETE, &deleted);
    notes
        .harness
        .takod
        .set_reply(method::NOTE_LIST, listed(&two));
    notes.right_click("note-2026-12-28-keys", cx);
    notes.click("delete-note", cx);
    assert!(notes.shows("deleted-note", cx));
    notes.click("page-repos", cx);
    notes.click("page-notes", cx);
    assert!(!notes.shows("deleted-note", cx));
}

#[gpui::test]
fn a_delete_that_fails_says_so_and_the_note_stays(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let error = RpcError::new(code::INTERNAL_ERROR, "the file changed");
    notes.harness.takod.fail_with(method::NOTE_DELETE, error);
    notes.right_click("note-2026-12-27-merge", cx);
    notes.click("delete-note", cx);
    assert!(notes.shows("cant-change-note", cx));
    assert!(notes.shows("note-2026-12-27-merge", cx));
}

#[gpui::test]
fn a_right_click_shows_a_menu_that_opens_and_copies(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.right_click("note-2026-12-27-merge", cx);
    assert!(notes.shows("note-menu", cx));
    notes.click("copy-note-path", cx);
    let copied = cx.read_from_clipboard().and_then(|copied| copied.text());
    assert_eq!(copied, Some(notes.path(MERGE).display().to_string()));
    notes.right_click("note-2026-12-27-merge", cx);
    notes.click("open-note", cx);
    assert!(!notes.shows("note-menu", cx));
    assert_eq!(notes.shown_note(cx).as_deref(), Some(MERGE));
}

#[gpui::test]
fn a_narrow_window_shows_the_list_or_the_note(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.resize_to(NARROW, cx);
    assert!(notes.shows("notes-list", cx));
    assert!(!notes.shows("note-pane", cx));
    notes.click("note-2026-12-27-merge", cx);
    assert!(!notes.shows("notes-list", cx));
    assert!(notes.shows("note-pane", cx));
    notes.click("all-notes", cx);
    assert!(notes.shows("notes-list", cx));
    assert!(!notes.shows("note-pane", cx));
}

#[gpui::test]
fn a_note_that_is_too_big_says_why_it_doesnt_open(cx: &mut TestAppContext) {
    let with_a_big_one = |folder: &Path| {
        let mut big = note(folder, KEYS, "export.md", "you");
        big["error"] = json!({
            "path": folder.join(format!("{KEYS}.md")),
            "line": null,
            "column": null,
            "message": Note::TOO_BIG,
        });
        fs::write(folder.join(format!("{KEYS}.md")), "a".repeat(2 << 20)).unwrap();
        assert!(!is_a_note(&big).opens());
        vec![big]
    };
    let notes = Notes::open_with(|_| Vec::new(), |_| {}, cx);
    let big = with_a_big_one(&notes.folder);
    notes
        .harness
        .takod
        .set_reply(method::NOTE_LIST, listed(&big));
    notes.harness.takod.notify_app(method::NOTE_CHANGED, None);
    cx.run_until_parked();
    assert!(notes.shows("cant-open-note", cx));
    assert!(notes.shows("show-note-in-finder", cx));
    assert!(!notes.shows("note-toolbar", cx));
}

#[gpui::test]
fn the_page_says_when_tako_still_indexes(cx: &mut TestAppContext) {
    let status = |state: &str| {
        json!({
            "rebuilding": false,
            "roots": [{
                "root": "/Users/example/.tako", "kind": "tako", "state": state,
                "files": 240, "total": 900, "error": null, "meaning": Meaning::default(),
            }],
        })
    };
    let indexing = status("indexing");
    let change = move |takod: &FakeTakod| takod.set_reply(method::INDEX_STATUS, &indexing);
    let notes = Notes::open_with(three_notes, change, cx);
    assert!(notes.shows("indexing-notes", cx));
}
