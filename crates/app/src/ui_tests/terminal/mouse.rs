use gpui::ModifiersChangedEvent;

use super::*;

const SHELL: &str = "api % git status\r\nmodified: a.ts\r\n";
const TAKES_THE_MOUSE: &str = "\u{1b}[?1049h\u{1b}[?1003h\u{1b}[?1006hmenu item";

fn drag(harness: &Harness, from: (u16, u16), to: (u16, u16), cx: &mut TestAppContext) {
    drag_with(harness, from, to, Modifiers::default(), cx);
}

fn drag_with(
    harness: &Harness,
    from: (u16, u16),
    to: (u16, u16),
    modifiers: Modifiers,
    cx: &mut TestAppContext,
) {
    let from = place(harness, from.0, from.1, 0.1, cx);
    let to = place(harness, to.0, to.1, 0.9, cx);
    hold(harness, from, 1, modifiers, cx);
    pointer(harness, cx).simulate_mouse_move(to, MouseButton::Left, modifiers);
    let_go(harness, to, modifiers, cx);
}

fn copy(harness: &Harness, expected: &str, cx: &mut TestAppContext) {
    put_on_the_clipboard("before", cx);
    press(harness, "cmd-c", cx);
    wait_until("the copy", cx, |cx| copied(cx).as_deref() != Some("before"));
    assert_eq!(copied(cx).as_deref(), Some(expected));
}

fn copies_nothing(harness: &Harness, cx: &mut TestAppContext) {
    put_on_the_clipboard("before", cx);
    press(harness, "cmd-c", cx);
    print(harness, "\r\nend of the check");
    wait_for_text(harness, "end of the check", cx);
    assert_eq!(copied(cx).as_deref(), Some("before"));
}

#[gpui::test]
fn a_drag_selects_and_cmd_c_copies(cx: &mut TestAppContext) {
    let harness = open_with(SHELL, &[terminal("1")], cx);
    wait_for_text(&harness, "a.ts", cx);
    drag(&harness, (6, 0), (8, 0), cx);
    copy(&harness, "git", cx);
    assert!(got_nothing(&harness));
    let view = view(&harness, cx);
    assert!(cx.read_entity(&view, |view, _| view.shown_notice().is_none()));
}

#[gpui::test]
fn more_clicks_select_a_word_and_a_line(cx: &mut TestAppContext) {
    let harness = open_with(SHELL, &[terminal("1")], cx);
    wait_for_text(&harness, "a.ts", cx);
    let at = place(&harness, 11, 0, 0.5, cx);
    for (clicks, expected) in [(2, "status"), (3, "api % git status")] {
        for count in 1..=clicks {
            hold(&harness, at, count, Modifiers::default(), cx);
            let_go(&harness, at, Modifiers::default(), cx);
        }
        copy(&harness, expected, cx);
    }
}

#[gpui::test]
fn cmd_c_with_nothing_selected_does_nothing(cx: &mut TestAppContext) {
    let harness = open_with(SHELL, &[terminal("1")], cx);
    wait_for_text(&harness, "a.ts", cx);
    copies_nothing(&harness, cx);
    assert!(got_nothing(&harness));
}

#[gpui::test]
fn typing_clears_the_selection(cx: &mut TestAppContext) {
    let harness = open_with(SHELL, &[terminal("1")], cx);
    wait_for_text(&harness, "a.ts", cx);
    drag(&harness, (6, 0), (8, 0), cx);
    press(&harness, "x", cx);
    assert_eq!(typed(&harness, 1), "x");
    copies_nothing(&harness, cx);
}

#[gpui::test]
fn an_ended_terminal_still_copies(cx: &mut TestAppContext) {
    let harness = open_with(SHELL, &[terminal("1")], cx);
    wait_for_text(&harness, "a.ts", cx);
    notify(&harness, &[ended("1", &json!({"code": 1}))], cx);
    harness.connector.close_shells();
    wait_for(&harness, "terminal-ended", cx);
    drag(&harness, (0, 0), (2, 0), cx);
    copy(&harness, "api", cx);
}

#[gpui::test]
fn a_drag_past_the_top_scrolls_and_selects_on(cx: &mut TestAppContext) {
    let lines: String = (0..300).map(|line| format!("line {line}\r\n")).collect();
    let harness = open_with(&lines, &[terminal("1")], cx);
    wait_for_text(&harness, "line 299", cx);
    let first_before = shown_text(&harness, cx).lines().next().unwrap().to_string();
    let from = place(&harness, 3, 2, 0.5, cx);
    let above = place(&harness, 0, 0, 0.1, cx) - point(px(0.), px(60.));
    hold(&harness, from, 1, Modifiers::default(), cx);
    pointer(&harness, cx).simulate_mouse_move(above, MouseButton::Left, Modifiers::default());
    for _ in 0..5 {
        cx.executor().advance_clock(Duration::from_millis(50));
    }
    wait_until("the scroll", cx, |cx| {
        !shown_text(&harness, cx).starts_with(&first_before)
    });
    let_go(&harness, above, Modifiers::default(), cx);
    put_on_the_clipboard("before", cx);
    press(&harness, "cmd-c", cx);
    wait_until("the copy", cx, |cx| copied(cx).as_deref() != Some("before"));
    let text = copied(cx).unwrap();
    assert!(text.contains(&format!("{first_before}\n")), "{text}");
    assert!(!text.starts_with(&first_before), "{text}");
}

#[gpui::test]
fn a_program_that_asks_for_the_mouse_gets_it(cx: &mut TestAppContext) {
    let harness = open_with(TAKES_THE_MOUSE, &[terminal("1")], cx);
    wait_for_text(&harness, "menu item", cx);
    let at = place(&harness, 5, 0, 0.5, cx);
    hold(&harness, at, 1, Modifiers::default(), cx);
    let_go(&harness, at, Modifiers::default(), cx);
    let clicks = "\u{1b}[<0;6;1M\u{1b}[<0;6;1m";
    assert_eq!(typed(&harness, clicks.len()), clicks);
}

#[gpui::test]
fn shift_selects_even_when_a_program_has_the_mouse(cx: &mut TestAppContext) {
    let harness = open_with(TAKES_THE_MOUSE, &[terminal("1")], cx);
    wait_for_text(&harness, "menu item", cx);
    drag_with(&harness, (5, 0), (8, 0), Modifiers::shift(), cx);
    copy(&harness, "item", cx);
    assert!(got_nothing(&harness));
}

#[gpui::test]
fn the_wheel_says_where_the_pointer_is(cx: &mut TestAppContext) {
    let harness = open_with(TAKES_THE_MOUSE, &[terminal("1")], cx);
    wait_for_text(&harness, "menu item", cx);
    let at = place(&harness, 4, 1, 0.5, cx);
    pointer(&harness, cx).simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(54.))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
    let turn = "\u{1b}[<64;5;2M";
    assert_eq!(typed(&harness, turn.len()), turn);
}

#[gpui::test]
fn holding_cmd_sends_a_program_nothing(cx: &mut TestAppContext) {
    let harness = open_with(TAKES_THE_MOUSE, &[terminal("1")], cx);
    wait_for_text(&harness, "menu item", cx);
    let at = place(&harness, 5, 0, 0.5, cx);
    pointer(&harness, cx).simulate_event(ModifiersChangedEvent {
        modifiers: Modifiers::command(),
        ..ModifiersChangedEvent::default()
    });
    hold(&harness, at, 1, Modifiers::command(), cx);
    let_go(&harness, at, Modifiers::command(), cx);
    assert!(got_nothing(&harness));
}
