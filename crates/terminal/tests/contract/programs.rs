use tako_terminal::{GhosttyCore, Modes, Screen, TerminalCore};

use crate::support::{core_with, lines, screen_of, without_revisions};

const ZSH: &[u8] = include_bytes!("../output/zsh.bin");
const VIM: &[u8] = include_bytes!("../output/vim.bin");
const LESS: &[u8] = include_bytes!("../output/less.bin");
const BUILD: &[u8] = include_bytes!("../output/build.bin");

fn after(output: &[u8]) -> Screen {
    screen_of(&mut core_with(output))
}

fn cursor_place(screen: &Screen) -> (u16, u16) {
    let cursor = screen.cursor.unwrap();
    (cursor.column, cursor.row)
}

#[test]
fn zsh_shows_its_prompt_and_colors() {
    let screen = after(ZSH);
    assert_eq!(
        lines(&screen),
        [
            "% ls -F",
            "greet.c         notes.txt       src/",
            "% print -P '%B%F{red}bold red%f%b \u{5b57} e<0301>'",
            "bold red \u{5b57} e\u{301}",
            "% echo typing",
        ]
    );
    assert_eq!(cursor_place(&screen), (13, 4));
    let bold = &screen.rows[3].spans[0];
    assert_eq!(bold.text, "bold red");
    assert!(bold.look.bold && bold.look.text.is_some());
    let expected = Modes {
        bracketed_paste: true,
        ..Modes::default()
    };
    assert_eq!(screen.modes, expected);
}

#[test]
fn vim_fills_the_screen() {
    let screen = after(VIM);
    let shown = lines(&screen);
    assert_eq!(shown.len(), 24);
    assert_eq!(shown[1], "line 2 of the notes");
    assert_eq!(shown[2], "x yline 4 of the notes");
    assert!(shown[23].starts_with("-- INSERT --"));
    assert_eq!(cursor_place(&screen), (2, 2));
    let expected = Modes {
        full_screen: true,
        takes_mouse: true,
        bracketed_paste: true,
    };
    assert_eq!(screen.modes, expected);
}

#[test]
fn less_shows_the_line_it_found() {
    let screen = after(LESS);
    let shown = lines(&screen);
    assert_eq!(shown[0], "line 40 of the notes");
    assert_eq!(shown[20..], ["line 60 of the notes", "~", "~", "(END)"]);
    assert!(screen.rows[23].spans[0].look.inverse);
    assert_eq!(cursor_place(&screen), (5, 23));
    assert!(screen.modes.full_screen && !screen.modes.takes_mouse);
}

#[test]
fn a_build_shows_its_warnings() {
    let screen = after(BUILD);
    let shown = lines(&screen);
    assert_eq!(shown.len(), 10);
    assert_eq!(shown[7], "    4 |   int unused = 1;");
    assert_eq!(shown[9], "2 warnings generated.");
    assert_eq!(cursor_place(&screen), (0, 10));
    assert_eq!(screen.modes, Modes::default());
}

#[test]
fn a_program_cut_at_any_byte_gives_the_same_screen() {
    for output in [ZSH, VIM, LESS, BUILD] {
        let whole = without_revisions(after(output));
        for cut in 0..=output.len() {
            let mut core = core_with(&output[..cut]);
            core.feed(&output[cut..]);
            assert_eq!(without_revisions(screen_of(&mut core)), whole, "{cut}");
        }
    }
}

#[test]
fn a_program_goes_on_after_a_restore_at_any_byte() {
    for output in [ZSH, VIM, LESS, BUILD] {
        let whole = without_revisions(after(output));
        for cut in 0..=output.len() {
            let snapshot = core_with(&output[..cut]).snapshot().unwrap();
            let mut core = GhosttyCore::restore(&mut &snapshot[..], &mut |_| {}).unwrap();
            core.feed(&output[cut..]);
            assert_eq!(without_revisions(screen_of(&mut core)), whole, "{cut}");
        }
    }
}
