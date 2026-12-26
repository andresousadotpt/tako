use std::fmt;

use global_hotkey::hotkey::{HotKey, Modifiers};
use gpui::{Keystroke, OperatingSystem};
use gpui_component::kbd::Kbd;
use serde_json::Value;

pub const DEFAULT: &str = "alt-space";
pub const OFF: &str = "off";
const NAMED_KEYS: [&str; 34] = [
    "space",
    "tab",
    "enter",
    "escape",
    "backspace",
    "delete",
    "home",
    "end",
    "pageup",
    "pagedown",
    "up",
    "down",
    "left",
    "right",
    "f1",
    "f2",
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    "f11",
    "f12",
    "f13",
    "f14",
    "f15",
    "f16",
    "f17",
    "f18",
    "f19",
    "f20",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    pub hotkey: HotKey,
    modifiers: String,
    key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Keys(Keys),
    Off,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CantRead;

impl Setting {
    pub fn read(value: Option<&Value>) -> Result<Setting, CantRead> {
        match value {
            None | Some(Value::Null) => Ok(Setting::default()),
            Some(Value::Bool(false)) => Ok(Setting::Off),
            Some(Value::String(name)) if name == OFF => Ok(Setting::Off),
            Some(Value::String(name)) => Keys::named(name).map(Setting::Keys).ok_or(CantRead),
            Some(_) => Err(CantRead),
        }
    }
}

impl Default for Setting {
    fn default() -> Setting {
        Keys::named(DEFAULT).map_or(Setting::Off, Setting::Keys)
    }
}

impl Keys {
    fn named(name: &str) -> Option<Keys> {
        let keystroke = Keystroke::parse_with_os(name, OperatingSystem::Mac).ok()?;
        Keys::pressed(&keystroke)
    }

    pub fn pressed(keystroke: &Keystroke) -> Option<Keys> {
        let held = keystroke.modifiers;
        let needs_no_held_key = !(held.platform || held.control || held.alt);
        if needs_no_held_key || held.function || !is_a_key(&keystroke.key) {
            return None;
        }
        let modifiers = [
            (held.control, Modifiers::CONTROL),
            (held.alt, Modifiers::ALT),
            (held.shift, Modifiers::SHIFT),
            (held.platform, Modifiers::META),
        ]
        .into_iter()
        .filter_map(|(is_held, modifier)| is_held.then_some(modifier))
        .collect();
        let key = keystroke.key.parse::<HotKey>().ok()?.key;
        Some(Keys {
            hotkey: HotKey::new(Some(modifiers), key),
            modifiers: modifiers_of(keystroke),
            key: Kbd::format(&without_modifiers(keystroke)),
        })
    }

    pub fn caps(&self) -> impl Iterator<Item = String> {
        let modifiers = self.modifiers.chars().map(String::from);
        modifiers.chain([self.key.clone()])
    }
}

impl fmt::Display for Keys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let is_a_word = self.key.chars().count() > 1;
        let space = if is_a_word { " " } else { "" };
        write!(formatter, "{}{space}{}", self.modifiers, self.key)
    }
}

fn is_a_key(key: &str) -> bool {
    key.len() == 1 || NAMED_KEYS.contains(&key)
}

fn without_modifiers(keystroke: &Keystroke) -> Keystroke {
    Keystroke {
        key: keystroke.key.clone(),
        ..Keystroke::default()
    }
}

fn modifiers_of(keystroke: &Keystroke) -> String {
    let all = Kbd::format(keystroke);
    let key = Kbd::format(&without_modifiers(keystroke));
    all.strip_suffix(&key).unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use global_hotkey::hotkey::Code;
    use serde_json::json;

    use super::*;

    fn read(name: &str) -> Result<Setting, CantRead> {
        Setting::read(Some(&json!(name)))
    }

    fn keys(name: &str) -> Keys {
        match read(name) {
            Ok(Setting::Keys(keys)) => keys,
            other => panic!("{name} is {other:?}"),
        }
    }

    #[test]
    fn with_no_setting_it_is_option_space() {
        let default = Setting::Keys(keys("alt-space"));
        assert_eq!(Setting::read(None), Ok(default.clone()));
        assert_eq!(Setting::read(Some(&Value::Null)), Ok(default));
        assert_eq!(
            keys("alt-space").hotkey,
            HotKey::new(Some(Modifiers::ALT), Code::Space)
        );
    }

    #[test]
    fn every_modifier_reaches_macos() {
        let all = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT | Modifiers::META;
        assert_eq!(
            keys("ctrl-alt-shift-cmd-t").hotkey,
            HotKey::new(Some(all), Code::KeyT)
        );
    }

    #[test]
    fn off_turns_it_off() {
        assert_eq!(read("off"), Ok(Setting::Off));
    }

    #[test]
    fn yaml_reads_a_bare_off_as_false() {
        assert_eq!(Setting::read(Some(&json!(false))), Ok(Setting::Off));
        assert_eq!(Setting::read(Some(&json!(true))), Err(CantRead));
    }

    #[test]
    fn a_key_needs_command_control_or_option() {
        for name in ["space", "shift-space", "f5", "fn-space"] {
            assert_eq!(read(name), Err(CantRead), "{name}");
        }
    }

    #[test]
    fn a_bad_value_cant_be_read() {
        for name in ["", "alt", "alt-", "alt-banana", "option space", "alt-a-b"] {
            assert_eq!(read(name), Err(CantRead), "{name}");
        }
        assert_eq!(Setting::read(Some(&json!(true))), Err(CantRead));
    }

    #[test]
    fn a_media_key_would_need_a_permission_so_tako_refuses_it() {
        for name in ["alt-mediaplaypause", "cmd-mediatracknext"] {
            assert!(name.split('-').nth(1).unwrap().parse::<HotKey>().is_ok());
            assert_eq!(read(name), Err(CantRead), "{name}");
        }
    }

    #[test]
    fn every_named_key_has_a_key_in_the_crate() {
        for key in NAMED_KEYS {
            assert!(read(&format!("cmd-{key}")).is_ok(), "{key}");
        }
    }

    #[test]
    fn it_shows_like_a_mac_shortcut() {
        assert_eq!(keys("alt-space").to_string(), "⌥ Space");
        assert_eq!(keys("shift-cmd-k").to_string(), "⇧⌘K");
        assert_eq!(keys("ctrl-alt-f5").to_string(), "⌃⌥ F5");
        assert_eq!(keys("cmd--").to_string(), "⌘-");
    }

    #[test]
    fn each_key_has_its_own_cap() {
        let caps = |name: &str| keys(name).caps().collect::<Vec<_>>();
        assert_eq!(caps("alt-space"), ["⌥", "Space"]);
        assert_eq!(caps("shift-cmd-k"), ["⇧", "⌘", "K"]);
    }
}
