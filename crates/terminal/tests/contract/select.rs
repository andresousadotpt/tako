use tako_terminal::{Cell, GhosttyCore, SelectBy, SelectStep, TerminalCore};

use crate::support::{core_with, screen_of};

fn at(column: u16, row: u16) -> Cell {
    Cell { column, row }
}

fn start(core: &mut GhosttyCore, cell: Cell, by: SelectBy) {
    core.select(SelectStep::Start {
        cell,
        into_cell: 0.1,
        by,
    });
}

fn extend(core: &mut GhosttyCore, cell: Cell) {
    core.select(SelectStep::Extend {
        cell,
        into_cell: 0.9,
    });
}

fn copy(core: &mut GhosttyCore) -> Option<String> {
    core.select(SelectStep::Copy)
}

#[test]
fn a_drag_selects_text_over_lines() {
    let mut core = core_with(b"first line  \r\nsecond line");
    start(&mut core, at(6, 0), SelectBy::Cell);
    extend(&mut core, at(5, 1));
    assert_eq!(copy(&mut core).unwrap(), "line\nsecond");
}

#[test]
fn a_click_alone_selects_nothing() {
    let mut core = core_with(b"some text");
    start(&mut core, at(2, 0), SelectBy::Cell);
    assert_eq!(copy(&mut core), None);
}

#[test]
fn a_word_and_a_line_are_selected_whole() {
    let mut core = core_with(b"git push origin");
    start(&mut core, at(5, 0), SelectBy::Word);
    assert_eq!(copy(&mut core).unwrap(), "push");
    start(&mut core, at(5, 0), SelectBy::Line);
    assert_eq!(copy(&mut core).unwrap(), "git push origin");
}

#[test]
fn a_copy_joins_a_line_that_only_wrapped() {
    let long = "word ".repeat(20);
    let mut core = core_with(long.as_bytes());
    start(&mut core, at(0, 0), SelectBy::Line);
    assert_eq!(copy(&mut core).unwrap(), long.trim_end());
}

#[test]
fn the_screen_shows_the_selection_until_it_is_cleared() {
    let mut core = core_with(b"git push origin");
    start(&mut core, at(5, 0), SelectBy::Word);
    assert_eq!(screen_of(&mut core).rows[0].selected, Some(4..8));
    core.select(SelectStep::Clear);
    assert_eq!(screen_of(&mut core).rows[0].selected, None);
    assert_eq!(copy(&mut core), None);
}

#[test]
fn a_web_address_in_the_text_is_a_link() {
    let core = core_with(b"see (https://example.com/a?b=c), or file:///etc/passwd");
    assert_eq!(
        core.link_at(at(12, 0)).unwrap(),
        "https://example.com/a?b=c"
    );
    assert_eq!(core.link_at(at(1, 0)), None);
    assert_eq!(core.link_at(at(40, 0)), None);
    assert_eq!(core.link_at(at(70, 20)), None);
}

#[test]
fn a_link_set_by_a_program_shows_its_real_address() {
    let core = core_with(
        b"\x1b]8;;https://example.com/real\x1b\\https://bank.example\x1b]8;;\x1b\\ \
          \x1b]8;;file:///etc/passwd\x1b\\notes\x1b]8;;\x1b\\",
    );
    assert_eq!(core.link_at(at(3, 0)).unwrap(), "https://example.com/real");
    assert_eq!(core.link_at(at(22, 0)), None);
}
