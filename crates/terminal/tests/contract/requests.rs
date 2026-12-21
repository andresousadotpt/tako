use tako_terminal::{GhosttyCore, GridSize, Request, SCROLLBACK_LINES, TerminalCore};

use crate::support::{SIZE, colors, core_with, numbered_lines, screen_of};

fn answer(output: &[u8]) -> Vec<Request> {
    GhosttyCore::new(SIZE).unwrap().feed(output)
}

fn answered(text: &str) -> Vec<Request> {
    vec![Request::Answer(text.as_bytes().to_vec())]
}

#[test]
fn a_program_that_asks_gets_an_answer_in_order() {
    assert_eq!(
        answer(b"ab\x1b[6n\x1b[5n\x1b[18t"),
        answered("\x1b[1;3R\x1b[0n\x1b[8;24;80t")
    );
}

#[test]
fn the_core_says_which_program_it_is() {
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        answer(b"\x1b[>q"),
        answered(&format!("\x1bP>|tako {version}\x1b\\"))
    );
}

#[test]
fn a_program_can_ask_for_the_colors() {
    let mut core = core_with(b"");
    core.set_colors(&colors(true));
    assert_eq!(
        core.feed(b"\x1b]11;?\x1b\\\x1b[?996n"),
        answered("\x1b]11;rgb:1414/1414/1414\x1b\\\x1b[?997;1n")
    );
}

#[test]
fn a_program_that_follows_the_theme_hears_a_change_once() {
    let mut core = core_with(b"\x1b[?2031h");
    core.set_colors(&colors(true));
    assert_eq!(core.set_colors(&colors(false)), answered("\x1b[?997;2n"));
    assert_eq!(core.set_colors(&colors(false)), []);
}

#[test]
fn a_program_that_follows_the_size_hears_a_resize() {
    let mut core = core_with(b"\x1b[?2048h");
    let size = GridSize {
        columns: 100,
        rows: 30,
        ..SIZE
    };
    assert_eq!(core.resize(size), answered("\x1b[48;30;100;480;800t"));
}

#[test]
fn a_title_is_short_and_clean() {
    assert_eq!(
        answer(b"\x1b]0;npm run dev\x07"),
        [Request::Title("npm run dev".to_string())]
    );
    let long = format!("\x1b]2;{}\x07", "a".repeat(300));
    assert_eq!(answer(long.as_bytes()), [Request::Title("a".repeat(100))]);
}

#[test]
fn a_program_can_set_the_clipboard_but_never_read_it() {
    assert_eq!(
        answer(b"\x1b]52;c;aGVsbG8=\x07"),
        [Request::CopyToClipboard("hello".to_string())]
    );
    assert_eq!(answer(b"\x1b]52;c;?\x07"), []);
}

#[test]
fn only_text_reaches_the_clipboard() {
    assert_eq!(answer(b"\x1b]52;c;//79\x07"), []);
}

#[test]
fn risky_questions_get_no_answer() {
    let title_report = b"\x1b]0;rm -rf\x07\x1b[21t";
    assert_eq!(answer(title_report), [Request::Title("rm -rf".to_string())]);
    assert_eq!(answer(b"secret\x1b[1;1;1;1;1;6*y"), []);
    assert_eq!(answer(b"\x1b[8;50;200t\x1b]9;hello\x07"), []);
    assert_eq!(answer(b"\x1b_Ga=T,t=f,f=100;L2V0Yy9wYXNzd2Q=\x1b\\"), []);
}

#[test]
fn a_flood_of_questions_gives_a_limited_answer() {
    let questions = b"\x1b[6n".repeat(100_000);
    let requests = answer(&questions);
    let [Request::Answer(bytes)] = &requests[..] else {
        panic!("expected one answer, got {} requests", requests.len());
    };
    assert!(bytes.len() <= 64 * 1024);
}

#[test]
fn the_scrollback_has_a_limit() {
    let mut core = core_with(&numbered_lines(SCROLLBACK_LINES * 3));
    let lines = usize::try_from(screen_of(&mut core).scroll.lines).unwrap();
    assert!(
        (SCROLLBACK_LINES * 9 / 10..SCROLLBACK_LINES + 1_000).contains(&lines),
        "{lines}"
    );
}
