use tako_terminal::{
    BadSnapshot, CANCEL_SEQUENCE, GhosttyCore, GridSize, Screen, Scroll, SnapshotError,
    TerminalCore, UNFINISHED_SEQUENCE_BYTES,
};

use crate::support::{
    SIZE, colors, core_with, lines, numbered_lines, screen_of, without_revisions,
};

fn restored(core: &mut GhosttyCore) -> GhosttyCore {
    let snapshot = core.snapshot().unwrap();
    GhosttyCore::restore(&mut &snapshot[..], &mut |_| {}).unwrap()
}

fn assert_same_screen(one: &mut GhosttyCore, other: &mut GhosttyCore) {
    assert_eq!(
        without_revisions(screen_of(one)),
        without_revisions(screen_of(other))
    );
}

#[test]
fn a_restored_core_has_the_same_screen_and_scrollback() {
    let mut core = core_with(&numbered_lines(5_000));
    core.set_colors(&colors(true));
    let mut copy = restored(&mut core);
    assert_same_screen(&mut core, &mut copy);
    core.scroll(Scroll::Top);
    copy.scroll(Scroll::Top);
    assert_same_screen(&mut core, &mut copy);
}

#[test]
fn a_restored_core_goes_on_with_later_output() {
    let full_screen = b"shell\x1b[?1049h\x1b[?1002h\x1b[?2004h\x1b[5;5Hprogram";
    let mut core = core_with(full_screen);
    let mut copy = restored(&mut core);
    assert_same_screen(&mut core, &mut copy);
    let leave = b"\x1b[31mred\x1b[?1049l\x1b[?1002lback";
    core.feed(leave);
    copy.feed(leave);
    assert_same_screen(&mut core, &mut copy);
    assert_eq!(lines(&screen_of(&mut copy)), ["shellback"]);
}

#[test]
fn a_sequence_cut_in_half_goes_on_after_a_restore() {
    let output = "a\x1b[1;31mb\u{5b57}\x1b]8;;https://example.com\x1b\\c".as_bytes();
    for cut in 0..=output.len() {
        let mut whole = core_with(output);
        let mut copy = restored(&mut core_with(&output[..cut]));
        copy.feed(&output[cut..]);
        assert_same_screen(&mut whole, &mut copy);
    }
}

#[test]
fn a_restore_keeps_the_size_and_answers_with_it() {
    let size = GridSize {
        columns: 100,
        rows: 30,
        cell_width: 9,
        cell_height: 18,
    };
    let mut core = core_with(b"");
    core.resize(size);
    let mut copy = restored(&mut core);
    let question = b"\x1b[14t\x1b[18t";
    assert_eq!(copy.feed(question), core.feed(question));
}

#[test]
fn the_screen_is_ready_before_the_scrollback() {
    let mut core = core_with(&numbered_lines(5_000));
    let snapshot = core.snapshot().unwrap();
    let mut rest = &snapshot[..];
    let mut ready = Screen::default();
    let mut copy = GhosttyCore::restore(&mut rest, &mut |screen| ready = screen).unwrap();
    assert_eq!(lines(&ready), lines(&screen_of(&mut copy)));
    assert!(ready.scroll.lines < screen_of(&mut copy).scroll.lines);
}

#[test]
fn a_sequence_that_is_too_long_blocks_the_snapshot_until_it_is_canceled() {
    let mut core = core_with(b"before");
    core.feed(b"\x1b]0;");
    core.feed(&vec![b'a'; UNFINISHED_SEQUENCE_BYTES + 1]);
    assert_eq!(core.snapshot(), Err(SnapshotError::UnfinishedSequence));
    core.feed(CANCEL_SEQUENCE);
    let mut copy = restored(&mut core);
    assert_eq!(lines(&screen_of(&mut copy)), ["before"]);
}

#[test]
fn a_broken_snapshot_is_an_error() {
    let snapshot = core_with(&numbered_lines(200)).snapshot().unwrap();
    let restore = |bytes: &[u8]| GhosttyCore::restore(&mut &bytes[..], &mut |_| {}).err();
    assert_eq!(restore(b""), Some(BadSnapshot));
    assert_eq!(restore(b"not a snapshot"), Some(BadSnapshot));
    assert_eq!(restore(&snapshot[..snapshot.len() / 2]), Some(BadSnapshot));
    let mut changed = snapshot.clone();
    changed[snapshot.len() / 2] ^= 0xff;
    assert_eq!(restore(&changed), Some(BadSnapshot));
}

#[test]
fn compressing_changes_nothing_you_see() {
    let mut core = core_with(&numbered_lines(5_000));
    let before = without_revisions(screen_of(&mut core));
    core.compress();
    assert_eq!(without_revisions(screen_of(&mut core)), before);
    core.scroll(Scroll::Top);
    let first = core.snapshot().unwrap();
    assert!(!first.is_empty());
    assert!(lines(&screen_of(&mut core))[0].starts_with("line "));
}

#[test]
fn a_clear_keeps_only_the_line_of_the_cursor() {
    let mut core = core_with(&numbered_lines(5_000));
    core.feed(b"$ make");
    let mut copy = restored(&mut core);
    let sequence = core.clear().unwrap();
    copy.feed(&sequence);
    for cleared in [&mut core, &mut copy] {
        let screen = screen_of(cleared);
        assert_eq!(lines(&screen), ["$ make"]);
        assert_eq!(screen.scroll.lines, u64::from(SIZE.rows));
        let cursor = screen.cursor.unwrap();
        assert_eq!((cursor.column, cursor.row), (6, 0));
    }
}

#[test]
fn a_clear_waits_for_the_end_of_a_sequence() {
    let mut core = core_with(b"text\x1b[3");
    assert_eq!(core.clear(), None);
    core.feed(b"1m");
    assert!(core.clear().is_some());
}

#[test]
fn a_clear_leaves_a_full_screen_program_alone() {
    let mut core = core_with(b"\x1b[?1049h\x1b[2;1Hprogram");
    assert_eq!(core.clear(), Some(Vec::new()));
    assert_eq!(lines(&screen_of(&mut core)), ["", "program"]);
}
