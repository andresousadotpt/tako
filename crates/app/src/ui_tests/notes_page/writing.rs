use super::*;

#[gpui::test]
fn what_you_type_is_in_the_file_after_a_pause(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.write_at_the_end("One more line", cx);
    assert_eq!(
        notes.on_disk(KEYS),
        format!("{HEAD}Text of {KEYS}\n"),
        "it waits until you stop typing"
    );
    notes.after(A_PAUSE, cx);
    assert_eq!(
        notes.on_disk(KEYS),
        format!("{HEAD}Text of {KEYS}\nOne more line")
    );
    assert!(notes.shows("note-editor", cx));
}

#[gpui::test]
fn it_saves_every_ten_seconds_while_you_keep_typing(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.click("note-text", cx);
    notes.press("cmd-down", cx);
    for _ in 0..21 {
        notes.type_text("a", cx);
        notes.after(Duration::from_millis(500), cx);
    }
    let on_disk = notes.on_disk(KEYS);
    assert!(on_disk.ends_with("aaaaaaaaaaaaaaaaaaaa"), "{on_disk}");
}

#[gpui::test]
fn cmd_s_and_another_note_save_at_once(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.write_at_the_end("Saved by hand", cx);
    notes.press("cmd-s", cx);
    assert!(notes.on_disk(KEYS).ends_with("Saved by hand"));
    notes.type_text(", and again", cx);
    notes.click("note-2026-12-27-merge", cx);
    assert!(notes.on_disk(KEYS).ends_with("Saved by hand, and again"));
    assert_eq!(notes.text(cx), format!("Text of {MERGE}\n"));
}

#[gpui::test]
fn leaving_the_page_saves_and_shows_the_text_with_its_marks(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.write_at_the_end("Before I leave", cx);
    notes.click("page-repos", cx);
    assert!(notes.on_disk(KEYS).ends_with("Before I leave"));
    notes.click("page-notes", cx);
    assert!(notes.shows("note-text", cx));
    assert!(!notes.shows("note-editor", cx));
}

#[gpui::test]
fn esc_stops_writing_and_saves(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.write_at_the_end("Done", cx);
    notes.press("escape", cx);
    assert!(!notes.shows("note-editor", cx));
    assert!(notes.on_disk(KEYS).ends_with("Done"));
}

#[gpui::test]
fn a_file_that_changed_shows_its_new_text_when_you_have_none(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    fs::write(notes.path(KEYS), format!("{HEAD}From another app\n")).unwrap();
    notes.after(ONE_LOOK, cx);
    assert_eq!(notes.text(cx), "From another app\n");
    assert!(!notes.shows("note-conflict", cx));
}

fn changed_on_both_sides(cx: &mut TestAppContext) -> Notes {
    let notes = Notes::open(cx);
    notes.write_at_the_end("Mine", cx);
    let theirs = "---\nby: you\nrepo: github.com/acme/web\n---\nTheirs\n";
    fs::write(notes.path(KEYS), theirs).unwrap();
    notes.after(A_PAUSE, cx);
    assert!(notes.shows("note-conflict", cx));
    assert_eq!(notes.on_disk(KEYS), theirs);
    assert!(notes.text(cx).ends_with("Mine"));
    notes
}

#[gpui::test]
fn keep_mine_writes_your_text_under_their_fields(cx: &mut TestAppContext) {
    let notes = changed_on_both_sides(cx);
    notes.click("keep-mine", cx);
    assert!(!notes.shows("note-conflict", cx));
    assert_eq!(
        notes.on_disk(KEYS),
        format!("---\nby: you\nrepo: github.com/acme/web\n---\nText of {KEYS}\nMine")
    );
}

#[gpui::test]
fn take_theirs_shows_the_text_on_disk(cx: &mut TestAppContext) {
    let notes = changed_on_both_sides(cx);
    notes.click("take-theirs", cx);
    assert!(!notes.shows("note-conflict", cx));
    assert_eq!(notes.text(cx), "Theirs\n");
}

#[gpui::test]
fn compare_shows_both_texts_and_goes_back(cx: &mut TestAppContext) {
    let notes = changed_on_both_sides(cx);
    notes.click("compare-notes", cx);
    assert!(notes.shows("back-to-your-note", cx));
    assert!(!notes.shows("note-toolbar", cx));
    notes.click("back-to-your-note", cx);
    assert!(notes.shows("note-conflict", cx));
    notes.click("compare-notes", cx);
    notes.click("keep-mine", cx);
    assert!(notes.on_disk(KEYS).ends_with("Mine"));
    assert!(notes.shows("note-toolbar", cx));
}

#[gpui::test]
fn a_deleted_file_can_be_saved_again(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    fs::remove_file(notes.path(KEYS)).unwrap();
    notes.after(ONE_LOOK, cx);
    assert!(notes.shows("note-conflict", cx));
    assert!(!notes.path(KEYS).exists());
    notes.click("save-note-again", cx);
    assert!(!notes.shows("note-conflict", cx));
    assert_eq!(notes.on_disk(KEYS), format!("{HEAD}Text of {KEYS}\n"));
}

#[gpui::test]
fn close_forgets_a_deleted_file(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    fs::remove_file(notes.path(KEYS)).unwrap();
    let two = three_notes(&notes.folder)[1..].to_vec();
    notes
        .harness
        .takod
        .set_reply(method::NOTE_LIST, listed(&two));
    notes.after(ONE_LOOK, cx);
    notes.click("close-note", cx);
    assert!(!notes.path(KEYS).exists());
    assert_eq!(notes.shown_note(cx).as_deref(), Some(MERGE));
}

#[gpui::test]
fn a_save_that_fails_keeps_your_text_and_tries_again_as_you_type(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.write_at_the_end("Not lost", cx);
    notes.lock_the_folder(true);
    notes.after(A_PAUSE, cx);
    assert!(!notes.on_disk(KEYS).contains("Not lost"));
    assert!(notes.text(cx).ends_with("Not lost"));
    notes.lock_the_folder(false);
    notes.type_text("!", cx);
    notes.after(A_PAUSE, cx);
    assert!(notes.on_disk(KEYS).ends_with("Not lost!"));
}

#[gpui::test]
fn a_button_marks_the_word_and_takes_the_mark_back(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.write_at_the_end("bold", cx);
    notes.press("alt-shift-left", cx);
    notes.click("mark-bold", cx);
    assert!(notes.text(cx).ends_with("**bold**"));
    notes.click("mark-bold", cx);
    assert!(notes.text(cx).ends_with("\nbold"));
    notes.click("mark-heading-1", cx);
    assert!(notes.text(cx).ends_with("\n# bold"));
}

fn made(notes: &Notes, text: &str, repo: Value) -> Value {
    let id = "2026-12-29-the-staging-key";
    let mut row = note(&notes.folder, id, "The staging key", "you");
    row["repo"] = repo;
    fs::write(notes.path(id), format!("---\nby: you\n---\n{text}")).unwrap();
    row
}

#[gpui::test]
fn a_new_note_gets_a_file_when_its_first_line_ends(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let row = made(&notes, "The staging key\n", Value::Null);
    notes.harness.takod.set_reply(method::NOTE_CREATE, &row);
    notes.harness.takod.set_reply(method::NOTE_GET, &row);
    notes.press("cmd-alt-n", cx);
    assert!(notes.shows("note-editor", cx));
    notes.type_text("The staging key", cx);
    notes.after(A_PAUSE, cx);
    assert!(notes.sent(method::NOTE_CREATE).is_empty());
    notes.press("enter", cx);
    notes.after(Duration::ZERO, cx);
    let asked = json!({"text": "The staging key\n", "repo": null});
    assert_eq!(notes.sent(method::NOTE_CREATE), [asked]);

    notes.type_text("works only on Fridays", cx);
    notes.after(A_PAUSE, cx);
    let whole = "---\nby: you\n---\nThe staging key\nworks only on Fridays";
    assert_eq!(notes.on_disk("2026-12-29-the-staging-key"), whole);
    assert_eq!(notes.sent(method::NOTE_CREATE).len(), 1);
}

#[gpui::test]
fn a_new_note_from_a_session_links_to_its_repo(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let info = json!({
        "session": "api", "folders": ["/w/api"], "repos": [{"folder": "/w/api", "repo": API}],
        "mode": "ask", "model": null, "arms": [],
    });
    notes.harness.takod.set_reply(method::SESSION_GET, info);
    notes.click("session-api", cx);
    notes.press("cmd-alt-n", cx);
    assert!(notes.shows("link-to-api", cx));
    notes.type_text("From a session", cx);
    notes.press("cmd-s", cx);
    assert_eq!(notes.last(method::NOTE_CREATE)["repo"], API);

    notes.click("session-api", cx);
    notes.press("cmd-alt-n", cx);
    notes.click("remove-link-to-api", cx);
    assert!(!notes.shows("link-to-api", cx));
}

#[gpui::test]
fn an_empty_new_note_leaves_no_file(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.click("new-note", cx);
    notes.type_text("  ", cx);
    notes.click("note-2026-12-27-merge", cx);
    notes.after(A_PAUSE, cx);
    assert!(notes.sent(method::NOTE_CREATE).is_empty());
}

#[gpui::test]
fn a_new_note_waits_for_takod(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let row = made(&notes, "Written while it was away", Value::Null);
    notes.click("new-note", cx);
    notes.harness.set_reachable(false);
    notes.harness.takod.close();
    cx.run_until_parked();
    notes.type_text("Written while it was away", cx);
    notes.press("cmd-s", cx);
    notes.harness.takod.set_reply(method::NOTE_CREATE, &row);
    let before = notes.sent(method::NOTE_CREATE).len();
    notes.harness.set_reachable(true);
    notes.after(Duration::from_secs(3), cx);
    assert_eq!(notes.sent(method::NOTE_CREATE).len(), before + 1);
    assert_eq!(
        notes.shown_note(cx).as_deref(),
        Some("2026-12-29-the-staging-key")
    );
}

#[gpui::test]
fn the_link_menu_links_a_file_and_the_cross_takes_it_away(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.harness.takod.set_reply(
        method::NOTE_FIND_LINKS,
        json!({
            "repos": [], "concepts": ["OAuth"],
            "code": [{"kind": "file", "path": "routes/sync.ts"}],
        }),
    );
    let mut linked = three_notes(&notes.folder)[0].clone();
    linked["code"] = json!(["routes/sync.ts"]);
    notes.harness.takod.set_reply(method::NOTE_LINK, &linked);
    notes.click("add-a-link", cx);
    assert!(notes.shows("pick-menu", cx));
    notes.type_text("sync", cx);
    notes.asked_for("sync", method::NOTE_FIND_LINKS);
    notes.click("pick-routes/sync.ts", cx);
    let links = json!({"repo": API, "code": ["routes/sync.ts"], "concepts": []});
    assert_eq!(notes.last(method::NOTE_LINK)["links"], links);
    assert!(notes.shows("link-to-routes/sync.ts", cx));

    let bare = three_notes(&notes.folder)[0].clone();
    notes.harness.takod.set_reply(method::NOTE_LINK, bare);
    notes.click("remove-link-to-routes/sync.ts", cx);
    assert_eq!(notes.last(method::NOTE_LINK)["links"]["code"], json!([]));
    assert!(!notes.shows("link-to-routes/sync.ts", cx));
}

#[gpui::test]
fn a_link_that_fails_says_so(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let error = RpcError::new(code::INVALID_REQUEST, "the file changed");
    notes.harness.takod.fail_with(method::NOTE_LINK, error);
    notes.click("remove-link-to-api", cx);
    assert!(notes.shows("cant-link-note", cx));
    assert!(notes.shows("link-to-api", cx));
}

#[gpui::test]
fn broken_fields_show_the_whole_file_with_no_buttons(cx: &mut TestAppContext) {
    let notes = Notes::open_with(|_| Vec::new(), |_| {}, cx);
    let broken = "---\nby: you\nrepo: [api\n---\n# Idempotency keys\n";
    fs::write(notes.path(KEYS), broken).unwrap();
    let mut row = three_notes(&notes.folder)[0].clone();
    row["error"] = json!({
        "path": notes.path(KEYS), "line": 3, "column": 5, "message": "expected `]`",
    });
    notes
        .harness
        .takod
        .set_reply(method::NOTE_LIST, listed(&[row]));
    notes.harness.takod.notify_app(method::NOTE_CHANGED, None);
    cx.run_until_parked();
    assert!(notes.shows("broken-fields", cx));
    assert_eq!(notes.text(cx), broken);
    let calls = notes.sent(method::NOTE_FIND_LINKS).len();
    notes.click("add-a-link", cx);
    assert_eq!(notes.sent(method::NOTE_FIND_LINKS).len(), calls);
}

#[gpui::test]
fn tab_goes_from_the_search_to_the_buttons_of_the_note(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.click("search-notes", cx);
    let mut stops = 0;
    while !notes.shows("pick-menu", cx) && stops < 40 {
        notes.press("tab", cx);
        notes.press("space", cx);
        stops += 1;
    }
    assert!(
        notes.shows("pick-menu", cx),
        "Tab never reaches the filters"
    );
}
