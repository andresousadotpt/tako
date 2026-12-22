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
