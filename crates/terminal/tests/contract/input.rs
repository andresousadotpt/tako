use tako_terminal::{
    Input, Key, KeyPress, Modifiers, MouseAction, MouseButton, MouseEvent, TerminalCore,
    UnsafePaste,
};

use crate::support::core_with;

const NONE: Modifiers = Modifiers {
    shift: false,
    control: false,
    option: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..NONE
};
const CONTROL: Modifiers = Modifiers {
    control: true,
    ..NONE
};
const OPTION: Modifiers = Modifiers {
    option: true,
    ..NONE
};

fn encoded(modes: &[u8], input: Input) -> String {
    let bytes = core_with(modes).encode(input).unwrap();
    String::from_utf8(bytes).unwrap()
}

fn press(key: Key, typed: Option<&str>, modifiers: Modifiers) -> Input {
    Input::Key(KeyPress {
        key,
        typed: typed.map(str::to_string),
        modifiers,
        repeated: false,
    })
}

fn paste(text: &str, confirmed: bool) -> Input {
    Input::Paste {
        text: text.to_string(),
        confirmed,
    }
}

fn mouse(action: MouseAction) -> Input {
    Input::Mouse(MouseEvent {
        action,
        x: 20.0,
        y: 40.0,
        modifiers: NONE,
    })
}

#[test]
fn a_plain_key_sends_its_text() {
    for (key, typed, modifiers, expected) in [
        ('a', "a", NONE, "a"),
        ('a', "A", SHIFT, "A"),
        ('1', "!", SHIFT, "!"),
        ('ç', "ç", NONE, "ç"),
        (' ', " ", NONE, " "),
    ] {
        assert_eq!(
            encoded(b"", press(Key::Character(key), Some(typed), modifiers)),
            expected
        );
    }
}

#[test]
fn finished_text_goes_as_it_is_without_control_characters() {
    for modes in [&b""[..], b"\x1b[?2004h", b"\x1b[>31u"] {
        let text = Input::Text("さ\u{1b}[2J\r\u{9b}é".to_string());
        assert_eq!(encoded(modes, text), "さ[2Jé");
    }
}

#[test]
fn option_types_the_character_of_the_keyboard() {
    for (key, typed) in [('l', "@"), ('5', "["), ('2', "€")] {
        assert_eq!(
            encoded(b"", press(Key::Character(key), Some(typed), OPTION)),
            typed
        );
    }
}

#[test]
fn option_with_an_arrow_or_delete_goes_by_word() {
    for (key, expected) in [
        (Key::Left, "\x1bb"),
        (Key::Right, "\x1bf"),
        (Key::Backspace, "\x1b\x7f"),
        (Key::Delete, "\x1bd"),
    ] {
        assert_eq!(encoded(b"", press(key, None, OPTION)), expected);
    }
}

#[test]
fn control_sends_control_characters() {
    for (key, expected) in [('c', "\x03"), ('d', "\x04"), ('l', "\x0c"), ('z', "\x1a")] {
        assert_eq!(
            encoded(b"", press(Key::Character(key), None, CONTROL)),
            expected
        );
    }
}

#[test]
fn named_keys_send_their_sequences() {
    for (key, expected) in [
        (Key::Enter, "\r"),
        (Key::Tab, "\t"),
        (Key::Escape, "\x1b"),
        (Key::Backspace, "\x7f"),
        (Key::Delete, "\x1b[3~"),
        (Key::Up, "\x1b[A"),
        (Key::PageUp, "\x1b[5~"),
        (Key::Function(5), "\x1b[15~"),
    ] {
        assert_eq!(encoded(b"", press(key, None, NONE)), expected, "{key:?}");
    }
}

#[test]
fn a_program_picks_how_arrows_are_sent() {
    let application_keys = b"\x1b[?1h";
    assert_eq!(
        encoded(application_keys, press(Key::Up, None, NONE)),
        "\x1bOA"
    );
}

#[test]
fn a_paste_of_one_line_goes_in() {
    assert_eq!(encoded(b"", paste("ls -la", false)), "ls -la");
}

#[test]
fn a_paste_with_a_line_break_needs_a_yes() {
    let mut core = core_with(b"");
    assert_eq!(core.encode(paste("ls\nrm x", false)), Err(UnsafePaste));
    assert_eq!(core.encode(paste("ls\nrm x", true)).unwrap(), b"ls\rrm x");
}

#[test]
fn bracketed_paste_takes_line_breaks() {
    assert_eq!(
        encoded(b"\x1b[?2004h", paste("ls\nrm x", false)),
        "\x1b[200~ls\nrm x\x1b[201~"
    );
}

#[test]
fn a_paste_that_ends_the_brackets_needs_a_yes_and_loses_its_escape() {
    let text = "ls\x1b[201~\nrm x";
    let mut core = core_with(b"\x1b[?2004h");
    assert_eq!(core.encode(paste(text, false)), Err(UnsafePaste));
    let confirmed = core.encode(paste(text, true)).unwrap();
    assert_eq!(confirmed, b"\x1b[200~ls [201~\nrm x\x1b[201~");
}

#[test]
fn a_long_paste_goes_in_whole() {
    let text = "a".repeat(100_000);
    assert_eq!(encoded(b"", paste(&text, false)), text);
}

#[test]
fn focus_is_sent_only_when_the_program_asks() {
    assert_eq!(encoded(b"", Input::Focus(true)), "");
    assert_eq!(encoded(b"\x1b[?1004h", Input::Focus(true)), "\x1b[I");
    assert_eq!(encoded(b"\x1b[?1004h", Input::Focus(false)), "\x1b[O");
}

#[test]
fn the_mouse_is_sent_only_when_the_program_asks() {
    let click = || mouse(MouseAction::Press(MouseButton::Left));
    assert_eq!(encoded(b"", click()), "");
    assert_eq!(encoded(b"\x1b[?1000h\x1b[?1006h", click()), "\x1b[<0;3;3M");
}

#[test]
fn a_drag_is_sent_once_per_cell() {
    let mut core = core_with(b"\x1b[?1002h\x1b[?1006h");
    core.encode(mouse(MouseAction::Press(MouseButton::Left)))
        .unwrap();
    let drag = |x: f32| {
        Input::Mouse(MouseEvent {
            action: MouseAction::Move(Some(MouseButton::Left)),
            x,
            y: 40.0,
            modifiers: NONE,
        })
    };
    assert_eq!(core.encode(drag(33.0)).unwrap(), b"\x1b[<32;5;3M");
    assert_eq!(core.encode(drag(35.0)).unwrap(), b"");
}

#[test]
fn the_wheel_sends_arrows_to_a_full_screen_program_with_no_mouse() {
    let up = || mouse(MouseAction::Press(MouseButton::WheelUp));
    assert_eq!(encoded(b"", up()), "");
    assert_eq!(encoded(b"\x1b[?1049h", up()), "\x1b[A\x1b[A\x1b[A");
}
