use super::*;
use crate::actions::CloseWindow;

impl Notes {
    fn asks_about(&self, cx: &mut TestAppContext) -> Vec<String> {
        let window = self.harness.window(cx);
        window
            .read_with(cx, |workspace, cx| {
                workspace.save_question().read(cx).files()
            })
            .unwrap()
    }

    fn quits_with_a_note_it_cant_save(cx: &mut TestAppContext) -> Notes {
        let notes = Notes::open(cx);
        notes.write_at_the_end("Not saved", cx);
        notes.lock_the_folder(true);
        notes.press("cmd-q", cx);
        assert_eq!(notes.harness.quits.get(), 0);
        assert_eq!(notes.asks_about(cx).len(), 1);
        assert!(notes.asks_about(cx)[0].ends_with("notes/2026-12-28-keys.md"));
        notes
    }
}

#[gpui::test]
fn quitting_saves_your_note_and_asks_nothing(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.write_at_the_end("Saved on the way out", cx);
    notes.press("cmd-q", cx);
    assert!(notes.on_disk(KEYS).ends_with("Saved on the way out"));
    assert!(notes.asks_about(cx).is_empty());
    assert_eq!(notes.harness.quits.get(), 1);
}

#[gpui::test]
fn closing_the_window_saves_your_note(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    notes.write_at_the_end("Saved on the way out", cx);
    notes.click("page-repos", cx);
    let window = notes.harness.window(cx);
    window
        .update(cx, |_, window, cx| {
            window.dispatch_action(Box::new(CloseWindow), cx)
        })
        .unwrap();
    cx.run_until_parked();
    assert!(notes.on_disk(KEYS).ends_with("Saved on the way out"));
    assert!(cx.update(|cx| shell::window(cx)).is_none());
}

#[gpui::test]
fn a_note_that_cant_be_saved_asks_before_tako_quits(cx: &mut TestAppContext) {
    let notes = Notes::quits_with_a_note_it_cant_save(cx);
    notes.click("dont-save", cx);
    assert_eq!(notes.harness.quits.get(), 1);
    assert!(!notes.on_disk(KEYS).contains("Not saved"));
}

#[gpui::test]
fn cancel_keeps_tako_and_your_text(cx: &mut TestAppContext) {
    let notes = Notes::quits_with_a_note_it_cant_save(cx);
    notes.click("cancel-leaving", cx);
    assert_eq!(notes.harness.quits.get(), 0);
    assert!(notes.text(cx).ends_with("Not saved"));
}

#[gpui::test]
fn save_tries_again_and_shows_the_note_that_still_fails(cx: &mut TestAppContext) {
    let notes = Notes::quits_with_a_note_it_cant_save(cx);
    notes.click("cancel-leaving", cx);
    notes.click("page-repos", cx);
    notes.press("cmd-q", cx);
    notes.click("save-and-leave", cx);
    assert_eq!(notes.harness.quits.get(), 0);
    assert!(notes.shows("note-pane", cx));
    assert!(notes.text(cx).ends_with("Not saved"));

    notes.lock_the_folder(false);
    notes.press("cmd-q", cx);
    assert_eq!(notes.harness.quits.get(), 1);
    assert!(notes.on_disk(KEYS).ends_with("Not saved"));
}

#[gpui::test]
fn a_new_note_that_takod_doesnt_take_asks_too(cx: &mut TestAppContext) {
    let notes = Notes::open(cx);
    let error = RpcError::new(code::INTERNAL_ERROR, "No space left on device");
    notes.harness.takod.fail_with(method::NOTE_CREATE, error);
    notes.click("new-note", cx);
    notes.type_text("The staging key", cx);
    notes.press("cmd-q", cx);
    assert_eq!(notes.harness.quits.get(), 0);
    assert_eq!(notes.asks_about(cx), ["The staging key"]);
}
