use std::ops::Range;

use gpui::{Bounds, Context, EntityInputHandler, Keystroke, Window};

use super::*;

const PROMPT: &str = "api % ";

fn open_and_focus(output: &str, cx: &mut TestAppContext) -> Harness {
    let harness = open_with(output, &[terminal("1")], cx);
    wait_for_text(&harness, "api %", cx);
    harness.click("terminal-screen", cx);
    harness
}

fn as_macos<R>(
    harness: &Harness,
    cx: &mut TestAppContext,
    act: impl FnOnce(&mut TerminalView, &mut Window, &mut Context<TerminalView>) -> R,
) -> R {
    let view = view(harness, cx);
    let done = harness
        .window(cx)
        .update(cx, |_, window, cx| {
            view.update(cx, |view, cx| act(view, window, cx))
        })
        .unwrap();
    cx.run_until_parked();
    done
}

fn compose(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    as_macos(harness, cx, |view, window, cx| {
        view.replace_and_mark_text_in_range(None, text, None, window, cx);
    });
}

fn finish(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    as_macos(harness, cx, |view, window, cx| {
        view.replace_text_in_range(None, text, window, cx);
    });
}

fn composed(harness: &Harness, cx: &mut TestAppContext) -> Option<Range<usize>> {
    as_macos(harness, cx, |view, window, cx| {
        view.marked_text_range(window, cx)
    })
}

fn list_place(
    harness: &Harness,
    range: Range<usize>,
    cx: &mut TestAppContext,
) -> Option<Bounds<Pixels>> {
    let mut window = pointer(harness, cx);
    let area = window.debug_bounds("terminal-screen").unwrap();
    as_macos(harness, cx, |view, window, cx| {
        view.bounds_for_range(range, area, window, cx)
    })
}

fn are_close(one: Pixels, other: Pixels) -> bool {
    f32::from(one - other).abs() < 0.01
}

fn go_to_the_last_column(harness: &Harness, cx: &mut TestAppContext) -> Bounds<Pixels> {
    let before = list_place(harness, 0..0, cx).unwrap();
    print(harness, "\u{1b}[1;999H");
    wait_until("the cursor in the last column", cx, |cx| {
        list_place(harness, 0..0, cx).is_some_and(|now| now.left() > before.left())
    });
    list_place(harness, 0..0, cx).unwrap()
}

fn press_that_types(harness: &Harness, key: &'static str, typed: &str, cx: &mut TestAppContext) {
    let mut keystroke = Keystroke::parse(key).unwrap();
    keystroke.key_char = Some(typed.to_string());
    let window = harness.window(cx);
    cx.dispatch_keystroke(window.into(), keystroke);
    cx.run_until_parked();
}

#[gpui::test]
fn only_the_finished_text_goes_to_the_program(cx: &mut TestAppContext) {
    let harness = open_and_focus(PROMPT, cx);
    compose(&harness, "さい", cx);
    compose(&harness, "さいし", cx);
    assert_eq!(composed(&harness, cx), Some(0..3));
    assert!(got_nothing(&harness));
    finish(&harness, "最初", cx);
    assert_eq!(composed(&harness, cx), None);
    assert_eq!(typed(&harness, "最初".len()), "最初");
    assert!(got_nothing(&harness));
}

#[gpui::test]
fn a_dead_key_waits_for_the_next_key(cx: &mut TestAppContext) {
    let harness = open_and_focus(PROMPT, cx);
    compose(&harness, "´", cx);
    assert!(got_nothing(&harness));
    finish(&harness, "é", cx);
    assert_eq!(typed(&harness, "é".len()), "é");
}

#[gpui::test]
fn text_you_cancel_goes_nowhere(cx: &mut TestAppContext) {
    let harness = open_and_focus(PROMPT, cx);
    compose(&harness, "さ", cx);
    compose(&harness, "", cx);
    assert_eq!(composed(&harness, cx), None);
    compose(&harness, "し", cx);
    as_macos(&harness, cx, |view, window, cx| {
        view.unmark_text(window, cx);
    });
    assert_eq!(composed(&harness, cx), None);
    assert!(got_nothing(&harness));
}

#[gpui::test]
fn a_program_that_asks_for_key_codes_still_gets_them(cx: &mut TestAppContext) {
    let harness = open_and_focus(&format!("\u{1b}[>8u{PROMPT}"), cx);
    press_that_types(&harness, "a", "a", cx);
    assert_eq!(typed(&harness, 5), "\u{1b}[97u");
    press_that_types(&harness, "enter", "\n", cx);
    assert_eq!(typed(&harness, 5), "\u{1b}[13u");
}

#[gpui::test]
fn the_list_of_macos_is_at_the_text_you_compose(cx: &mut TestAppContext) {
    let harness = open_and_focus(&format!("{PROMPT}\u{1b}[?25l"), cx);
    let at_the_cursor = list_place(&harness, 0..0, cx).unwrap();
    let start = place(&harness, 6, 0, 0., cx);
    assert!(are_close(at_the_cursor.left(), start.x));
    assert!(at_the_cursor.top() < start.y && start.y < at_the_cursor.bottom());

    compose(&harness, "さいし", cx);
    let all = list_place(&harness, 0..3, cx).unwrap();
    let last = list_place(&harness, 2..3, cx).unwrap();
    assert!(are_close(all.left(), start.x));
    assert!(last.left() > all.left());
    assert!(are_close(last.right(), all.right()));
}

#[gpui::test]
fn text_with_no_room_moves_left_and_takes_the_list_along(cx: &mut TestAppContext) {
    let harness = open_and_focus(PROMPT, cx);
    let last_cell = go_to_the_last_column(&harness, cx);
    let cells = |count: f32| last_cell.size.width * count;
    compose(&harness, "さいし", cx);
    let all = list_place(&harness, 0..3, cx).unwrap();
    assert!(are_close(all.right(), last_cell.right()));
    assert!(are_close(all.size.width, cells(6.)));
    let middle = list_place(&harness, 1..2, cx).unwrap();
    assert!(are_close(middle.left(), all.left() + cells(2.)));
    assert!(are_close(middle.size.width, cells(2.)));
}

#[gpui::test]
fn the_list_stays_in_the_row_when_the_text_is_longer(cx: &mut TestAppContext) {
    let harness = open_and_focus(PROMPT, cx);
    let row_start = place(&harness, 0, 0, 0., cx);
    let last_cell = go_to_the_last_column(&harness, cx);
    compose(&harness, &"さ".repeat(500), cx);
    let hidden = list_place(&harness, 0..1, cx).unwrap();
    assert!(are_close(hidden.left(), row_start.x));
    assert!(are_close(hidden.size.width, px(0.)));
    let end = list_place(&harness, 499..500, cx).unwrap();
    assert!(are_close(end.right(), last_cell.right()));
    assert!(are_close(end.size.width, last_cell.size.width * 2.));
}

#[gpui::test]
fn composing_goes_to_the_end_first(cx: &mut TestAppContext) {
    let lines: String = (0..200).map(|line| format!("line {line}\r\n")).collect();
    let harness = open_and_focus(&format!("{lines}{PROMPT}"), cx);
    scroll(&harness, 400., cx);
    wait_for(&harness, "go-to-the-end", cx);
    compose(&harness, "さ", cx);
    wait_until_gone(&harness, "go-to-the-end", cx);
    assert_eq!(composed(&harness, cx), Some(0..1));
}

#[gpui::test]
fn composing_stops_when_the_focus_moves(cx: &mut TestAppContext) {
    let harness = open_and_focus(PROMPT, cx);
    compose(&harness, "さ", cx);
    harness
        .window(cx)
        .update(cx, |_, window, cx| window.blur(cx))
        .unwrap();
    cx.run_until_parked();
    assert_eq!(composed(&harness, cx), None);
    assert!(got_nothing(&harness));
}

#[gpui::test]
fn you_cant_compose_in_a_terminal_that_ended(cx: &mut TestAppContext) {
    let harness = open_and_focus(PROMPT, cx);
    compose(&harness, "さ", cx);
    notify(&harness, &[ended("1", &json!({"code": 1}))], cx);
    assert_eq!(composed(&harness, cx), None);
    let accepts = as_macos(&harness, cx, |view, window, cx| {
        view.accepts_text_input(window, cx)
    });
    assert!(!accepts);
}
