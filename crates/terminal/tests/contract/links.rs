use tako_terminal::{Cell, GhosttyCore, Link, Scroll, TerminalCore};

use crate::support::{SIZE, core_with, numbered_lines, screen_of};

fn link_at(core: &GhosttyCore, column: u16, row: u16) -> Option<Link> {
    core.link_at(Cell { column, row })
}

fn address_at(core: &GhosttyCore, column: u16, row: u16) -> Option<String> {
    link_at(core, column, row).map(|link| link.address)
}

fn cells_of(link: &Link) -> Vec<(u16, u16, u16)> {
    let cells = link.cells.iter();
    cells
        .map(|cells| (cells.row, cells.columns.start, cells.columns.end))
        .collect()
}

#[test]
fn a_web_address_in_the_text_is_a_link() {
    let core = core_with(b"see (https://example.com/a?b=c), or file:///etc/passwd");
    let link = link_at(&core, 12, 0).unwrap();
    assert_eq!(link.address, "https://example.com/a?b=c");
    assert!(link.opens);
    assert_eq!(cells_of(&link), [(0, 5, 30)]);
    assert_eq!(link_at(&core, 1, 0), None);
    assert_eq!(link_at(&core, 40, 0), None);
    assert_eq!(link_at(&core, 70, 20), None);
}

#[test]
fn only_the_address_in_a_word_is_the_link() {
    let core = core_with(b"url=http://localhost:3000/a.");
    assert_eq!(link_at(&core, 1, 0), None);
    assert_eq!(link_at(&core, 27, 0), None);
    let link = link_at(&core, 4, 0).unwrap();
    assert_eq!(cells_of(&link), [(0, 4, 27)]);
}

#[test]
fn a_link_set_by_a_program_shows_its_real_address() {
    let core = core_with(
        b"\x1b]8;;https://example.com/real\x1b\\https://bank.example\x1b]8;;\x1b\\ \
          \x1b]8;;file:///etc/passwd\x1b\\notes\x1b]8;;\x1b\\",
    );
    let link = link_at(&core, 3, 0).unwrap();
    assert_eq!(link.address, "https://example.com/real");
    assert_eq!(cells_of(&link), [(0, 0, 20)]);
    let file = link_at(&core, 22, 0).unwrap();
    assert_eq!(file.address, "file:///etc/passwd");
    assert!(!file.opens);
    assert_eq!(cells_of(&file), [(0, 21, 26)]);
}

#[test]
fn an_address_that_wraps_is_one_link() {
    let address = format!("https://example.com/{}", "a".repeat(100));
    let core = core_with(format!("see {address} now").as_bytes());
    for (column, row) in [(10, 0), (3, 1)] {
        let link = link_at(&core, column, row).unwrap();
        assert_eq!(link.address, address);
        assert_eq!(cells_of(&link), [(0, 4, 80), (1, 0, 44)]);
    }
}

#[test]
fn an_address_that_fills_the_row_ends_at_a_real_line_break() {
    let address = format!("https://example.com/{}", "a".repeat(60));
    let core = core_with(format!("{address}\r\nnext").as_bytes());
    assert_eq!(address_at(&core, 10, 0).unwrap(), address);
    assert_eq!(link_at(&core, 0, 1), None);
}

#[test]
fn a_link_is_found_when_you_scrolled_up() {
    let mut output = b"https://example.com/first\r\n".to_vec();
    output.extend(numbered_lines(100));
    let mut core = core_with(&output);
    assert_eq!(link_at(&core, 3, 0), None);
    core.scroll(Scroll::Top);
    assert!(!screen_of(&mut core).is_at_end());
    let link = link_at(&core, 3, 0).unwrap();
    assert_eq!(link.address, "https://example.com/first");
    assert_eq!(cells_of(&link), [(0, 0, 25)]);
}

#[test]
fn wide_and_other_letters_keep_their_cells() {
    let core = core_with("字 https://example.com/字a b".as_bytes());
    let link = link_at(&core, 24, 0).unwrap();
    assert_eq!(link.address, "https://example.com/%E5%AD%97a");
    assert_eq!(cells_of(&link), [(0, 3, 26)]);
}

#[test]
fn a_look_alike_site_shows_its_real_name() {
    let set = "\x1b]8;;https://\u{430}pple.com/\u{202e}gpj\x1b\\apple.com\x1b]8;;\x1b\\";
    let core = core_with(set.as_bytes());
    assert_eq!(
        address_at(&core, 2, 0).unwrap(),
        "https://xn--pple-43d.com/%E2%80%AEgpj"
    );
}

#[test]
fn a_long_address_stays_whole() {
    let address = |length: usize| format!("https://example.com/{}", "a".repeat(length));
    let set = format!("\x1b]8;;{}\x1b\\report\x1b]8;;\x1b\\", address(2_000));
    let core = core_with(set.as_bytes());
    assert_eq!(address_at(&core, 2, 0).unwrap(), address(2_000));
    let core = core_with(address(5_000).as_bytes());
    assert_eq!(address_at(&core, 2, 20).unwrap(), address(5_000));
}

#[test]
fn an_address_that_never_ends_is_no_link() {
    let core = core_with(format!("https://example.com/{}", "a".repeat(20_000)).as_bytes());
    assert_eq!(link_at(&core, 2, 20), None);
}

#[test]
fn a_screen_full_of_one_link_is_one_link() {
    let cells = usize::from(SIZE.columns) * usize::from(SIZE.rows);
    let set = format!("\x1b]8;;https://example.com/\x1b\\{}", "x".repeat(cells));
    let core = core_with(set.as_bytes());
    let link = link_at(&core, 40, 12).unwrap();
    assert_eq!(link.cells.len(), usize::from(SIZE.rows));
}
