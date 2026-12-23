use tako_terminal::{
    Cell, CursorShape, GhosttyCore, GridSize, Rgb, Screen, Scroll, TerminalCore, columns_of,
};

use crate::support::{
    SIZE, colors, core_with, lines, numbered_lines, screen_of, without_revisions,
};

#[test]
fn text_has_its_look_and_place() {
    let mut core = core_with("a \x1b[1;4;38;2;1;2;3mbold\x1b[0m\x1b[5G\u{5b57}!".as_bytes());
    let screen = screen_of(&mut core);
    assert_eq!(screen.row_text(0), "a bo\u{5b57}!");
    let bold = &screen.rows[0].spans[1];
    assert_eq!((bold.column, bold.columns, &bold.text[..]), (2, 2, "bo"));
    assert!(bold.look.bold && bold.look.underline && !bold.look.italic);
    let color = Rgb {
        red: 1,
        green: 2,
        blue: 3,
    };
    assert_eq!(bold.look.text, Some(color));
}

#[test]
fn a_character_takes_the_columns_it_gets_on_screen() {
    for (character, columns) in [
        ('a', 1),
        ('´', 1),
        ('é', 1),
        ('さ', 2),
        ('。', 2),
        ('ｱ', 1),
        ('한', 2),
        ('😀', 2),
        ('\u{301}', 0),
    ] {
        assert_eq!(columns_of(character), columns, "{character:?}");
        let mut core = core_with(format!("a{character}").as_bytes());
        let cursor = screen_of(&mut core).cursor.unwrap();
        assert_eq!(cursor.column, 1 + columns, "{character:?}");
    }
}

#[test]
fn the_cursor_has_the_shape_the_program_asks_for() {
    let mut core = core_with(b"ab\x1b[5 q");
    let cursor = screen_of(&mut core).cursor.unwrap();
    assert_eq!((cursor.column, cursor.row), (2, 0));
    assert_eq!((cursor.shape, cursor.blinks), (CursorShape::Bar, true));
    core.feed(b"\x1b[?25l");
    assert_eq!(screen_of(&mut core).cursor, None);
}

#[test]
fn a_hidden_cursor_still_has_the_place_where_you_type() {
    let mut core = core_with(b"a\xe5\xad\x97b\x1b[?25l\x1b[1;3H");
    let screen = screen_of(&mut core);
    assert_eq!(screen.cursor, None);
    assert_eq!(screen.types_at, Some(Cell { column: 1, row: 0 }));
}

#[test]
fn only_changed_rows_get_a_new_revision() {
    let mut core = core_with(b"one\r\ntwo\r\nthree");
    let mut screen = Screen::default();
    core.read_changed_rows(&mut screen);
    let before = screen.clone();
    core.feed(b"!");
    core.read_changed_rows(&mut screen);
    assert_eq!(screen.row_text(2), "three!");
    assert_eq!(screen.rows[0].revision, before.rows[0].revision);
    assert!(screen.rows[2].revision > before.rows[2].revision);
}

#[test]
fn a_screen_that_missed_a_read_gets_every_row() {
    let mut core = core_with(b"one\r\n");
    let mut late = Screen::default();
    core.read_changed_rows(&mut late);
    core.feed(b"two\r\n");
    screen_of(&mut core);
    core.feed(b"three");
    core.read_changed_rows(&mut late);
    assert_eq!(lines(&late), ["one", "two", "three"]);
}

#[test]
fn a_new_theme_changes_old_output() {
    let mut core = core_with(b"\x1b[31mred");
    let mut screen = Screen::default();
    core.set_colors(&colors(true));
    core.read_changed_rows(&mut screen);
    let dark = screen.clone();
    core.set_colors(&colors(false));
    core.read_changed_rows(&mut screen);
    assert_eq!(dark.background, colors(true).background);
    assert_eq!(screen.background, colors(false).background);
    assert_eq!(
        screen.rows[0].spans[0].look.text,
        Some(colors(false).colors[1])
    );
}

#[test]
fn a_resize_wraps_lines_again() {
    let mut core = core_with(b"0123456789");
    core.resize(GridSize { columns: 5, ..SIZE });
    assert_eq!(lines(&screen_of(&mut core)), ["01234", "56789"]);
    core.resize(SIZE);
    assert_eq!(lines(&screen_of(&mut core)), ["0123456789"]);
}

#[test]
fn a_size_of_zero_does_not_crash() {
    let nothing = GridSize {
        columns: 0,
        rows: 0,
        cell_width: 0,
        cell_height: 0,
    };
    let mut core = GhosttyCore::new(nothing).unwrap();
    core.feed(b"text\r\n");
    core.resize(nothing);
    assert_eq!(screen_of(&mut core).rows.len(), 1);
}

#[test]
fn you_can_scroll_back_and_return() {
    let mut core = core_with(&numbered_lines(100));
    core.scroll(Scroll::Lines(-10));
    let screen = screen_of(&mut core);
    assert_eq!(screen.row_text(0), "line 68");
    assert_eq!(screen.scroll.first_shown, 67);
    assert!(!screen.is_at_end());
    core.scroll(Scroll::Top);
    assert_eq!(screen_of(&mut core).row_text(0), "line 1");
    core.scroll(Scroll::Bottom);
    let screen = screen_of(&mut core);
    assert_eq!(screen.row_text(0), "line 78");
    assert!(screen.is_at_end());
}

#[test]
fn a_program_can_say_when_its_drawing_is_done() {
    let mut core = core_with(b"\x1b[?2026hhalf");
    assert!(core.is_mid_drawing());
    core.feed(b" done\x1b[?2026l");
    assert!(!core.is_mid_drawing());
}

#[test]
fn cutting_output_at_any_byte_gives_the_same_screen() {
    let output = "\x1b[2J\x1b[H\x1b]0;title\x07\x1b[1;38;5;200mhi \u{1f469}\u{200d}\u{1f4bb}\x1b[0m\r\n\x1b[?2004h\x1b[7mbar\x1b[K".as_bytes();
    let whole = without_revisions(screen_of(&mut core_with(output)));
    for cut in 0..=output.len() {
        let mut core = core_with(&output[..cut]);
        core.feed(&output[cut..]);
        assert_eq!(without_revisions(screen_of(&mut core)), whole, "{cut}");
    }
}

#[test]
fn a_character_with_many_marks_shows_in_full() {
    let with_marks = format!("a{}", "\u{301}".repeat(60));
    let mut core = core_with(format!("{with_marks}b").as_bytes());
    assert_eq!(screen_of(&mut core).row_text(0), format!("{with_marks}b"));
}
