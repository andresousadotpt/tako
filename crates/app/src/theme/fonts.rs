use std::borrow::Cow;

use gpui::{App, Global, SharedString};
use serde_json::Value;

pub const UI_FONT_SETTING: &str = "ui_font";
pub const MONO_FONT_SETTING: &str = "mono_font";
pub const DEFAULT_UI_FONT: &str = "Inter";
pub const DEFAULT_MONO_FONT: &str = "JetBrains Mono";

const BUNDLED: [&[u8]; 7] = [
    include_bytes!("../../../../assets/fonts/inter/Inter-Regular.ttf"),
    include_bytes!("../../../../assets/fonts/inter/Inter-SemiBold.ttf"),
    include_bytes!("../../../../assets/fonts/inter/Inter-Bold.ttf"),
    include_bytes!("../../../../assets/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../../../assets/fonts/jetbrains-mono/JetBrainsMono-Bold.ttf"),
    include_bytes!("../../../../assets/fonts/jetbrains-mono/JetBrainsMono-Italic.ttf"),
    include_bytes!("../../../../assets/fonts/jetbrains-mono/JetBrainsMono-BoldItalic.ttf"),
];

const DRAW_SYMBOLS_FOR_LETTERS: [&str; 5] = [
    "Bodoni Ornaments",
    "Webdings",
    "Wingdings",
    "Wingdings 2",
    "Wingdings 3",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fonts {
    pub ui: SharedString,
    pub mono: SharedString,
}

impl Default for Fonts {
    fn default() -> Fonts {
        Fonts {
            ui: DEFAULT_UI_FONT.into(),
            mono: DEFAULT_MONO_FONT.into(),
        }
    }
}

impl Fonts {
    pub fn from_settings(values: &Value) -> Fonts {
        Fonts {
            ui: named_font(values, UI_FONT_SETTING).unwrap_or(DEFAULT_UI_FONT.into()),
            mono: named_font(values, MONO_FONT_SETTING).unwrap_or(DEFAULT_MONO_FONT.into()),
        }
    }

    pub fn keep_installed(self, installed: &[String]) -> Fonts {
        let is_installed = |name: &SharedString| installed.iter().any(|font| font == name.as_ref());
        Fonts {
            ui: if is_installed(&self.ui) {
                self.ui
            } else {
                DEFAULT_UI_FONT.into()
            },
            mono: if is_installed(&self.mono) {
                self.mono
            } else {
                DEFAULT_MONO_FONT.into()
            },
        }
    }
}

fn named_font(values: &Value, key: &str) -> Option<SharedString> {
    values
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| SharedString::from(name.to_string()))
}

impl Global for Fonts {}

pub fn can_write_its_name(font: &str) -> bool {
    !DRAW_SYMBOLS_FOR_LETTERS.contains(&font)
}

pub fn load_bundled(cx: &mut App) {
    let files = BUNDLED.iter().map(|file| Cow::Borrowed(*file)).collect();
    if let Err(error) = cx.text_system().add_fonts(files) {
        tracing::warn!(%error, "can't load the bundled fonts");
    }
}

pub fn installed(cx: &App) -> Vec<String> {
    cx.text_system().all_font_names()
}

pub fn to_pick_from(cx: &App) -> Vec<String> {
    let is_for_macos_only = |name: &String| name.starts_with('.');
    let mut names = installed(cx);
    names.retain(|name| !is_for_macos_only(name));
    names.sort_by_cached_key(|name| name.to_lowercase());
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_symbol_font_cant_write_its_name() {
        assert!(!can_write_its_name("Wingdings 2"));
        assert!(can_write_its_name("Menlo"));
    }

    #[test]
    fn missing_settings_give_the_bundled_fonts() {
        assert_eq!(Fonts::from_settings(&json!({})), Fonts::default());
    }

    #[test]
    fn the_settings_name_the_fonts() {
        let fonts = Fonts::from_settings(&json!({"ui_font": "Helvetica", "mono_font": "Menlo"}));
        assert_eq!(fonts.ui, "Helvetica");
        assert_eq!(fonts.mono, "Menlo");
    }

    #[test]
    fn a_blank_or_wrong_type_setting_gives_the_default() {
        let fonts = Fonts::from_settings(&json!({"ui_font": "  ", "mono_font": 12}));
        assert_eq!(fonts, Fonts::default());
    }

    #[test]
    fn a_font_that_is_not_installed_falls_back_to_the_default() {
        let installed = vec!["Inter".to_string(), "Menlo".to_string()];
        let fonts = Fonts {
            ui: "Gone Sans".into(),
            mono: "Menlo".into(),
        }
        .keep_installed(&installed);
        assert_eq!(fonts.ui, DEFAULT_UI_FONT);
        assert_eq!(fonts.mono, "Menlo");
    }
}
