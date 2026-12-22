use gpui::{KeyDownEvent, Keystroke};
use tako_terminal::{Key, KeyPress, Modifiers};

const FUNCTION_KEYS: std::ops::RangeInclusive<u8> = 1..=25;

pub fn press_of(event: &KeyDownEvent) -> Option<KeyPress> {
    let stroke = &event.keystroke;
    if stroke.modifiers.platform {
        return None;
    }
    Some(KeyPress {
        key: key_of(stroke)?,
        typed: typed_text(stroke),
        modifiers: Modifiers {
            shift: stroke.modifiers.shift,
            control: stroke.modifiers.control,
            option: stroke.modifiers.alt,
        },
        repeated: event.is_held,
    })
}

pub fn types_text(event: &KeyDownEvent) -> bool {
    let is_text = |typed: &String| !typed.chars().any(char::is_control);
    !event.is_held
        && !event.keystroke.modifiers.platform
        && typed_text(&event.keystroke).is_some_and(|typed| is_text(&typed))
}

fn typed_text(stroke: &Keystroke) -> Option<String> {
    stroke.key_char.clone().filter(|_| {
        let modifiers = &stroke.modifiers;
        !modifiers.control && !modifiers.function
    })
}

fn key_of(stroke: &Keystroke) -> Option<Key> {
    let named = match stroke.key.as_str() {
        "enter" => Key::Enter,
        "tab" => Key::Tab,
        "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "insert" => Key::Insert,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "space" => Key::Character(' '),
        other => return function_key(other).or_else(|| character(other)),
    };
    Some(named)
}

fn function_key(name: &str) -> Option<Key> {
    let number: u8 = name.strip_prefix('f')?.parse().ok()?;
    FUNCTION_KEYS
        .contains(&number)
        .then_some(Key::Function(number))
}

fn character(name: &str) -> Option<Key> {
    let mut characters = name.chars();
    let first = characters.next()?;
    characters.next().is_none().then_some(Key::Character(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_down(keystroke: &'static str, typed: Option<&str>, is_held: bool) -> KeyDownEvent {
        let mut keystroke = Keystroke::parse(keystroke).unwrap();
        keystroke.key_char = typed.map(str::to_string);
        KeyDownEvent {
            keystroke,
            is_held,
            prefer_character_input: false,
        }
    }

    fn press(keystroke: &'static str, typed: Option<&str>) -> Option<KeyPress> {
        press_of(&key_down(keystroke, typed, false))
    }

    #[test]
    fn a_letter_keeps_what_it_types() {
        let press = press("shift-a", Some("A")).unwrap();
        assert_eq!(press.key, Key::Character('a'));
        assert_eq!(press.typed.as_deref(), Some("A"));
        assert!(press.modifiers.shift);
    }

    #[test]
    fn ctrl_types_nothing() {
        let press = press("ctrl-c", None).unwrap();
        assert_eq!(press.key, Key::Character('c'));
        assert_eq!(press.typed, None);
        assert!(press.modifiers.control);
    }

    #[test]
    fn option_types_the_character_of_the_keyboard() {
        let press = press("alt-2", Some("@")).unwrap();
        assert_eq!(press.typed.as_deref(), Some("@"));
        assert!(press.modifiers.option);
    }

    #[test]
    fn named_keys_have_their_own_key() {
        for (name, key) in [
            ("space", Key::Character(' ')),
            ("f5", Key::Function(5)),
            ("f", Key::Character('f')),
            ("pageup", Key::PageUp),
            ("escape", Key::Escape),
        ] {
            assert_eq!(press(name, None).unwrap().key, key, "{name}");
        }
    }

    #[test]
    fn macos_reads_the_keys_that_type_text_first() {
        for (keystroke, typed, is_held, expected) in [
            ("a", Some("a"), false, true),
            ("alt-e", Some("´"), false, true),
            ("space", Some(" "), false, true),
            ("a", Some("a"), true, false),
            ("enter", Some("\n"), false, false),
            ("ctrl-c", None, false, false),
            ("cmd-j", Some("j"), false, false),
            ("up", None, false, false),
        ] {
            let event = key_down(keystroke, typed, is_held);
            assert_eq!(types_text(&event), expected, "{keystroke}");
        }
    }

    #[test]
    fn command_belongs_to_tako() {
        assert_eq!(press("cmd-j", Some("j")), None);
    }
}
