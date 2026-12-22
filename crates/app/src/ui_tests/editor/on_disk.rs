use std::collections::BTreeSet;
use std::time::Duration;

use gpui_component::input::Position;
use tako_protocol::arm::ArmUpdate;

use super::*;
use crate::actions::SaveFile;

const NET: &str = "lib/net.ts";
const OPENED: &str = "one\ntwo\nthree\n";
const MINE: &str = "one\nmine two\nthree\n";

fn a_second_later(cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
}

fn opened(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo
}

fn with_unsaved_text(cx: &mut TestAppContext) -> Repo {
    let repo = opened(cx);
    repo.type_text("mine ", cx);
    repo
}

impl Repo {
    fn arm_writes(&self, text: &str) {
        fs::write(self.file(NET), text).unwrap();
    }

    fn arm_writes_and_you_see(&self, text: &str, cx: &mut TestAppContext) {
        self.arm_writes(text);
        a_second_later(cx);
    }

    fn arm_deletes_it(&self, cx: &mut TestAppContext) {
        fs::remove_file(self.file(NET)).unwrap();
        a_second_later(cx);
    }

    fn text_is(&self, text: &str, cx: &mut TestAppContext) {
        assert_eq!(self.text(cx).as_deref(), Some(text));
    }

    fn read<T>(&self, cx: &mut TestAppContext, read: impl FnOnce(&EditorView, &App) -> T) -> T {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| read(editor, cx))
    }

    fn lights_up(&self, cx: &mut TestAppContext) -> bool {
        self.read(cx, |editor, cx| {
            let file = editor.shown_file().expect("no file is open");
            let lit = file.lit_lines.as_ref();
            lit.is_some_and(|lines| lines.has_provider(cx))
        })
    }

    fn who_changed(&self, cx: &mut TestAppContext) -> Option<String> {
        self.read(cx, |editor, cx| {
            let file = editor.shown_file().expect("no file is open");
            editor.who_changed(file, cx).map(|arm| arm.0)
        })
    }

    fn scroll_to(&self, y: f64, cx: &mut TestAppContext) {
        let editor = self.editor(cx);
        cx.update_entity(&editor, |editor, cx| {
            let text = editor.shown_file().unwrap().text.clone();
            text.update(cx, |text, cx| text.set_scroll_y_f64(y, cx));
        });
        cx.run_until_parked();
    }

    fn scrolled(&self, cx: &mut TestAppContext) -> f64 {
        self.read(cx, |editor, cx| {
            editor.shown_file().unwrap().text.read(cx).scroll_y_f64()
        })
    }

    fn arm_calls_a_tool(&self, kind: &str, cx: &mut TestAppContext) {
        let update = ArmUpdate {
            arm: tako_protocol::arm::ArmId("writer".to_string()),
            update: json!({
                "sessionUpdate": "tool_call",
                "toolCallId": format!("call-{kind}"),
                "title": "A tool",
                "kind": kind,
                "status": "completed",
                "locations": [{"path": self.file(NET)}],
            }),
        };
        let update = serde_json::to_value(update).unwrap();
        self.harness
            .takod
            .notify_app(method::ARM_UPDATE, Some(update));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn a_saved_file_takes_the_new_text_and_keeps_your_place(cx: &mut TestAppContext) {
    let repo = opened(cx);
    repo.type_text("my ", cx);
    repo.press("cmd-s", cx);
    repo.arm_writes_and_you_see("zero\nzero and a half\none\nmy two\nTHREE\n", cx);
    repo.text_is("zero\nzero and a half\none\nmy two\nTHREE\n", cx);
    assert_eq!(repo.caret(cx), (3, 3));
    assert!(!repo.sees("disk-banner", cx));
    assert!(!repo.sees("unsaved", cx));
    assert!(repo.lights_up(cx));
    a_second_later(cx);
    assert!(!repo.lights_up(cx));
    repo.press("cmd-z", cx);
    repo.text_is("one\nmy two\nthree\n", cx);
    repo.press("cmd-z", cx);
    repo.text_is("one\ntwo\nthree\n", cx);
}

#[gpui::test]
fn the_lines_on_screen_stay_on_screen(cx: &mut TestAppContext) {
    let lines = |lines: std::ops::Range<usize>| -> String {
        lines.map(|line| format!("line {line}\n")).collect()
    };
    let repo = Repo::with_two_files(cx);
    repo.arm_writes(&lines(0..500));
    repo.click("path-0-0", cx);
    repo.scroll_to(-2_200., cx);
    assert_eq!(repo.scrolled(cx), -2_200.);
    let new_text = format!("new\nnew\n{}", lines(0..500));
    repo.arm_writes_and_you_see(&new_text, cx);
    assert_eq!(repo.scrolled(cx), -2_244.);
    let new_text = format!("{new_text}more\n");
    repo.arm_writes_and_you_see(&new_text, cx);
    assert_eq!(repo.scrolled(cx), -2_244.);
    repo.text_is(&new_text, cx);
}

#[gpui::test]
fn unsaved_text_stays_and_a_save_waits_for_your_answer(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    assert!(repo.sees("disk-banner", cx));
    repo.press("cmd-s", cx);
    repo.press("cmd-s", cx);
    assert_eq!(repo.on_disk(NET), "theirs\n");
    repo.text_is(MINE, cx);
    assert!(repo.sees("disk-banner", cx));
    assert!(!repo.sees("save-failed", cx));
    repo.type_text("more ", cx);
    repo.text_is("one\nmine more two\nthree\n", cx);
}

#[gpui::test]
fn the_same_text_on_disk_counts_as_saved(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    repo.arm_writes_and_you_see(MINE, cx);
    assert!(!repo.sees("disk-banner", cx));
    assert!(!repo.sees("unsaved", cx));
    repo.type_text("again ", cx);
    repo.press("cmd-s", cx);
    assert_eq!(repo.on_disk(NET), "one\nmine again two\nthree\n");
}

#[gpui::test]
fn the_old_text_back_on_disk_ends_the_question(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    repo.arm_writes_and_you_see("one\ntwo\nthree\n", cx);
    assert!(!repo.sees("disk-banner", cx));
    assert!(repo.sees("unsaved", cx));
    repo.press("cmd-s", cx);
    assert_eq!(repo.on_disk(NET), MINE);
}

#[gpui::test]
fn the_banner_names_the_arm_whose_tool_call_changed_the_file(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_calls_a_tool("read", cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    assert_eq!(repo.who_changed(cx), None);
    repo.arm_calls_a_tool("edit", cx);
    assert_eq!(repo.who_changed(cx).as_deref(), Some("writer"));
    repo.click("take-theirs", cx);
    repo.type_text("mine ", cx);
    repo.arm_writes_and_you_see("from another app\n", cx);
    assert!(repo.sees("disk-banner", cx));
    assert_eq!(repo.who_changed(cx), None);
}

#[gpui::test]
fn keep_mine_writes_your_text_over_the_new_file(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    repo.click("keep-mine", cx);
    assert_eq!(repo.on_disk(NET), MINE);
    assert!(!repo.sees("disk-banner", cx));
    assert!(!repo.sees("unsaved", cx));
    a_second_later(cx);
    repo.text_is(MINE, cx);
}

#[gpui::test]
fn keep_mine_stops_when_the_file_changed_again(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    repo.arm_writes("theirs, again\n");
    repo.click("keep-mine", cx);
    assert_eq!(repo.on_disk(NET), "theirs, again\n");
    repo.text_is(MINE, cx);
    assert!(repo.sees("disk-banner", cx));
    assert!(!repo.sees("save-failed", cx));
    repo.click("keep-mine", cx);
    assert_eq!(repo.on_disk(NET), MINE);
}

#[gpui::test]
fn a_keep_mine_that_fails_says_why_and_the_question_stays(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    fs::set_permissions(repo.file(NET), PermissionsExt::from_mode(0o444)).unwrap();
    repo.click("keep-mine", cx);
    assert!(repo.sees("save-failed", cx));
    assert!(repo.sees("disk-banner", cx));
    assert_eq!(repo.on_disk(NET), "theirs\n");
    repo.text_is(MINE, cx);
}

#[gpui::test]
fn undo_after_take_theirs_brings_your_text_back(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("one\nfrom the Writer\nthree\n", cx);
    repo.click("take-theirs", cx);
    repo.text_is("one\nfrom the Writer\nthree\n", cx);
    assert!(!repo.sees("disk-banner", cx));
    assert!(!repo.sees("unsaved", cx));
    repo.press("cmd-z", cx);
    repo.text_is(MINE, cx);
    assert!(repo.sees("unsaved", cx));
    a_second_later(cx);
    assert!(!repo.sees("disk-banner", cx));
    repo.press("cmd-s", cx);
    assert_eq!(repo.on_disk(NET), MINE);
}

#[gpui::test]
fn compare_shows_both_texts_and_back_returns_to_yours(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("one\nfrom the Writer\nthree\n", cx);
    repo.click("compare-texts", cx);
    assert!(repo.sees("compare", cx));
    assert!(!repo.sees("editor-text", cx));
    repo.type_text("typed", cx);
    repo.press("cmd-s", cx);
    assert_eq!(repo.on_disk(NET), "one\nfrom the Writer\nthree\n");
    repo.arm_writes_and_you_see("one\nagain\nthree\n", cx);
    assert!(repo.sees("compare", cx));
    repo.click("back-to-your-text", cx);
    assert!(!repo.sees("compare", cx));
    repo.type_text("and ", cx);
    repo.text_is("one\nmine and two\nthree\n", cx);
    repo.click("compare-texts", cx);
    repo.click("take-theirs", cx);
    assert!(!repo.sees("compare", cx));
    repo.text_is("one\nagain\nthree\n", cx);
}

#[gpui::test]
fn compare_has_no_close_button(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    assert!(repo.sees("close-editor", cx));
    repo.click("compare-texts", cx);
    assert!(!repo.sees("close-editor", cx));
}

#[gpui::test]
fn compare_ends_when_there_is_nothing_to_compare(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    repo.click("compare-texts", cx);
    repo.arm_deletes_it(cx);
    assert!(!repo.sees("compare", cx));
    repo.click("save-again", cx);
    assert_eq!(repo.on_disk(NET), MINE);
}

#[gpui::test]
fn a_deleted_file_comes_back_only_when_you_say_so(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_deletes_it(cx);
    assert!(repo.sees("disk-banner", cx));
    assert!(!repo.file(NET).exists());
    repo.click("save-again", cx);
    assert_eq!(repo.on_disk(NET), MINE);
    assert!(!repo.sees("disk-banner", cx));
    assert!(!repo.sees("unsaved", cx));
}

#[gpui::test]
fn a_save_before_you_know_of_the_delete_asks_first(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    fs::remove_file(repo.file(NET)).unwrap();
    repo.press("cmd-s", cx);
    assert!(!repo.file(NET).exists());
    assert!(repo.sees("disk-banner", cx));
    assert!(!repo.sees("save-failed", cx));
}

#[gpui::test]
fn the_text_of_a_deleted_file_is_not_lost_without_a_question(cx: &mut TestAppContext) {
    let repo = opened(cx);
    repo.arm_deletes_it(cx);
    assert!(repo.sees("unsaved", cx));
    repo.press("cmd-w", cx);
    assert_eq!(repo.asks_about(cx), [NET]);
    repo.click("cancel-leaving", cx);
    repo.click("close-deleted", cx);
    assert!(!repo.sees("editor", cx));
    assert_eq!(repo.asks_about(cx), Vec::<String>::new());
    assert_eq!(repo.unsaved(cx), Vec::<String>::new());
}

#[gpui::test]
fn close_asks_when_you_typed_in_the_deleted_file(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_deletes_it(cx);
    repo.click("close-deleted", cx);
    assert_eq!(repo.asks_about(cx), [NET]);
    repo.click("save-and-leave", cx);
    assert_eq!(repo.on_disk(NET), MINE);
    assert!(!repo.sees("editor", cx));
}

#[gpui::test]
fn a_link_to_a_deleted_file_shows_the_text_you_still_have(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.click("path-0-1", cx);
    fs::remove_file(repo.file(NET)).unwrap();
    repo.click("path-0-0", cx);
    repo.text_is(MINE, cx);
    assert!(repo.sees("disk-banner", cx));
    assert!(!repo.sees("cant-open", cx));
}

#[gpui::test]
fn a_new_file_with_the_same_name_is_never_written_over(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_deletes_it(cx);
    repo.arm_writes("a new file\n");
    repo.click("save-again", cx);
    assert_eq!(repo.on_disk(NET), "a new file\n");
    repo.text_is(MINE, cx);
    assert!(repo.sees("compare-texts", cx));
    assert!(!repo.sees("save-again", cx));
    repo.press("cmd-s", cx);
    assert_eq!(repo.on_disk(NET), "a new file\n");
}

#[gpui::test]
fn a_new_file_with_the_same_name_does_not_replace_the_only_copy(cx: &mut TestAppContext) {
    let repo = opened(cx);
    repo.arm_deletes_it(cx);
    repo.arm_writes_and_you_see("a new file\n", cx);
    repo.text_is(OPENED, cx);
    assert!(repo.sees("compare-texts", cx));
    assert!(repo.sees("unsaved", cx));
    repo.click("take-theirs", cx);
    repo.text_is("a new file\n", cx);
    assert!(!repo.sees("disk-banner", cx));
    assert!(!repo.sees("unsaved", cx));
}

#[gpui::test]
fn the_only_copy_stays_when_the_new_file_is_not_text(cx: &mut TestAppContext) {
    let repo = opened(cx);
    repo.arm_deletes_it(cx);
    fs::write(repo.file(NET), b"\0\x01").unwrap();
    a_second_later(cx);
    repo.text_is(OPENED, cx);
    assert!(repo.sees("save-failed", cx));
    assert!(repo.sees("unsaved", cx));
    repo.arm_writes_and_you_see(OPENED, cx);
    assert!(!repo.sees("save-failed", cx));
    assert!(!repo.sees("unsaved", cx));
}

#[gpui::test]
fn the_question_stays_when_you_undo_what_you_typed(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    repo.press("cmd-z", cx);
    repo.text_is(OPENED, cx);
    a_second_later(cx);
    repo.text_is(OPENED, cx);
    assert!(repo.sees("disk-banner", cx));
    assert!(repo.sees("unsaved", cx));
    repo.click("keep-mine", cx);
    assert_eq!(repo.on_disk(NET), OPENED);
    assert!(!repo.sees("disk-banner", cx));
    assert!(!repo.sees("unsaved", cx));
}

#[gpui::test]
fn a_change_while_a_save_runs_is_never_lost(cx: &mut TestAppContext) {
    let mut outcomes = BTreeSet::new();
    for ticks in 0..12 {
        let repo = with_unsaved_text(cx);
        let window = repo.harness.window(cx);
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_action(Box::new(SaveFile), cx)
        })
        .unwrap();
        for _ in 0..ticks {
            cx.executor().tick();
        }
        let was_saved = repo.on_disk(NET) == MINE;
        outcomes.insert(was_saved);
        repo.arm_writes("theirs\n");
        cx.run_until_parked();
        assert_eq!(repo.on_disk(NET), "theirs\n", "after {ticks} ticks");
        a_second_later(cx);
        repo.text_is(if was_saved { "theirs\n" } else { MINE }, cx);
        assert_eq!(repo.sees("disk-banner", cx), !was_saved);
        assert_eq!(repo.on_disk(NET), "theirs\n");
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }
    assert_eq!(outcomes.len(), 2);
}

#[gpui::test]
fn text_typed_while_the_save_runs_stays_unsaved(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    let window = repo.harness.window(cx);
    cx.update_window(window.into(), |_, window, cx| {
        window.dispatch_action(Box::new(SaveFile), cx)
    })
    .unwrap();
    repo.type_text("and more ", cx);
    a_second_later(cx);
    repo.text_is("one\nmine and more two\nthree\n", cx);
    let on_disk = repo.on_disk(NET);
    assert_eq!(
        repo.sees("unsaved", cx),
        on_disk != "one\nmine and more two\nthree\n"
    );
    assert!(!repo.sees("disk-banner", cx));
}

#[gpui::test]
fn a_change_while_the_save_question_shows_stops_the_save(cx: &mut TestAppContext) {
    for is_seen in [true, false] {
        let repo = with_unsaved_text(cx);
        repo.press("cmd-q", cx);
        assert_eq!(repo.asks_about(cx), [NET]);
        repo.arm_writes("theirs\n");
        if is_seen {
            a_second_later(cx);
        }
        repo.click("save-and-leave", cx);
        assert_eq!(repo.harness.quits.get(), 0);
        assert_eq!(repo.on_disk(NET), "theirs\n");
        repo.text_is(MINE, cx);
        assert!(repo.sees("disk-banner", cx));
        assert_eq!(repo.asks_about(cx), Vec::<String>::new());
        let window = repo.harness.window(cx);
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }
}

#[gpui::test]
fn dont_save_leaves_the_changed_file(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.press("cmd-q", cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    repo.click("dont-save", cx);
    assert_eq!(repo.harness.quits.get(), 1);
    assert_eq!(repo.on_disk(NET), "theirs\n");
}

#[gpui::test]
fn an_arm_that_writes_many_times_in_a_row_shows_the_last_text(cx: &mut TestAppContext) {
    let repo = opened(cx);
    for number in 0..40 {
        repo.arm_writes(&format!("one\n{number}\ntwo\nthree\n"));
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.executor().tick();
    }
    a_second_later(cx);
    repo.text_is("one\n39\ntwo\nthree\n", cx);
    assert_eq!(repo.caret(cx), (2, 0));
    assert!(!repo.sees("disk-banner", cx));
    assert!(!repo.sees("unsaved", cx));
}

#[gpui::test]
fn what_you_type_while_an_arm_writes_is_never_lost(cx: &mut TestAppContext) {
    for start in 0..8 {
        let repo = opened(cx);
        let mut typed = String::new();
        for number in 0..30 {
            repo.arm_writes(&format!("one\ntwo\nthree\n{number}\n"));
            cx.executor().advance_clock(Duration::from_millis(400));
            for _ in 0..number % 5 {
                cx.executor().tick();
            }
            if number >= start {
                repo.type_text("x", cx);
                typed.push('x');
                let text = repo.text(cx).unwrap();
                assert!(text.contains(&format!("\n{typed}two\n")), "{text:?}");
            }
            if number % 7 == 6 {
                repo.press("cmd-s", cx);
                assert_eq!(repo.on_disk(NET), format!("one\ntwo\nthree\n{number}\n"));
            }
        }
        a_second_later(cx);
        assert!(repo.sees("disk-banner", cx));
        repo.click("keep-mine", cx);
        assert!(repo.on_disk(NET).contains(&format!("\n{typed}two\n")));
        let window = repo.harness.window(cx);
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }
}

#[gpui::test]
fn the_file_is_checked_when_the_window_comes_to_the_front(cx: &mut TestAppContext) {
    let repo = opened(cx);
    let window = repo.harness.window(cx);
    let mut window = VisualTestContext::from_window(window.into(), cx);
    window.deactivate_window();
    repo.arm_writes("theirs\n");
    window.run_until_parked();
    window.update(|window, _| window.activate_window());
    window.run_until_parked();
    repo.text_is("theirs\n", cx);
}

#[gpui::test]
fn a_file_that_is_not_on_screen_is_checked_when_it_comes_back(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    repo.click("path-0-1", cx);
    repo.arm_writes_and_you_see("theirs\n", cx);
    assert!(!repo.sees("disk-banner", cx));
    repo.click("path-0-0", cx);
    assert!(repo.sees("disk-banner", cx));
    repo.text_is(MINE, cx);
}

#[gpui::test]
fn a_saved_file_that_stops_being_text_says_so(cx: &mut TestAppContext) {
    let repo = opened(cx);
    fs::write(repo.file(NET), [0, 1, 2]).unwrap();
    a_second_later(cx);
    assert!(repo.sees("cant-open", cx));
}

#[gpui::test]
fn unsaved_text_stays_when_the_file_stops_being_text(cx: &mut TestAppContext) {
    let repo = with_unsaved_text(cx);
    fs::write(repo.file(NET), [0, 1, 2]).unwrap();
    a_second_later(cx);
    repo.press("cmd-s", cx);
    assert!(repo.sees("save-failed", cx));
    repo.text_is(MINE, cx);
    assert_eq!(fs::read(repo.file(NET)).unwrap(), [0, 1, 2]);
    repo.arm_writes_and_you_see("text again\n", cx);
    assert!(repo.sees("disk-banner", cx));
    assert!(!repo.sees("save-failed", cx));
}

#[gpui::test]
fn a_library_file_you_cant_edit_follows_the_disk_too(cx: &mut TestAppContext) {
    let repo = Repo::open(&[("link.ts", None)], cx);
    let outside = repo.root.join("outside.ts");
    fs::write(&outside, "library\n").unwrap();
    symlink(&outside, repo.file("link.ts")).unwrap();
    repo.click("path-0-0", cx);
    fs::write(&outside, "new library\n").unwrap();
    a_second_later(cx);
    repo.text_is("new library\n", cx);
    assert!(repo.sees("read-only", cx));
    fs::remove_file(&outside).unwrap();
    a_second_later(cx);
    assert!(repo.sees("close-deleted", cx));
    assert!(!repo.sees("save-again", cx));
    repo.click("close-deleted", cx);
    assert!(!repo.sees("editor", cx));
}

#[gpui::test]
fn a_caret_past_the_new_end_moves_to_the_last_line(cx: &mut TestAppContext) {
    let repo = opened(cx);
    let editor = repo.editor(cx);
    let window = repo.harness.window(cx);
    cx.update_window(window.into(), |_, window, cx| {
        let text = editor.read(cx).shown_file().unwrap().text.clone();
        text.update(cx, |text, cx| {
            text.set_cursor_position(Position::new(3, 0), window, cx)
        });
    })
    .unwrap();
    repo.arm_writes_and_you_see("one\n", cx);
    assert_eq!(repo.caret(cx), (1, 0));
}
