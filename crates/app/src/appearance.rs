use gpui::{App, Global, WindowAppearance};
use gpui_component::{Theme, ThemeMode};
use serde_json::Value;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    SameAsMacOs,
    Light,
    Dark,
}

pub const SETTING: &str = "appearance";

impl Appearance {
    pub fn from_setting(value: &Value) -> Appearance {
        match value.as_str() {
            Some("light") => Appearance::Light,
            Some("dark") => Appearance::Dark,
            _ => Appearance::SameAsMacOs,
        }
    }

    pub fn setting(self) -> &'static str {
        match self {
            Appearance::SameAsMacOs => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }
}

#[derive(Default)]
struct ChosenAppearance(Appearance);

impl Global for ChosenAppearance {}

pub fn init(cx: &mut App) {
    cx.set_global(ChosenAppearance::default());
    apply(cx);
}

pub fn chosen(cx: &App) -> Appearance {
    cx.try_global::<ChosenAppearance>()
        .map(|chosen| chosen.0)
        .unwrap_or_default()
}

pub fn choose(appearance: Appearance, cx: &mut App) {
    cx.set_global(ChosenAppearance(appearance));
    apply(cx);
}

pub fn follow_macos(cx: &mut App) {
    if chosen(cx) == Appearance::SameAsMacOs {
        apply(cx);
    }
}

pub fn theme_mode(appearance: Appearance, macos: WindowAppearance) -> ThemeMode {
    match appearance {
        Appearance::SameAsMacOs => ThemeMode::from(macos),
        Appearance::Light => ThemeMode::Light,
        Appearance::Dark => ThemeMode::Dark,
    }
}

fn apply(cx: &mut App) {
    let mode = theme_mode(chosen(cx), cx.window_appearance());
    Theme::change(mode, None, cx);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_setting_reads_back_as_the_same_appearance() {
        for appearance in [Appearance::SameAsMacOs, Appearance::Light, Appearance::Dark] {
            let value = json!(appearance.setting());
            assert_eq!(Appearance::from_setting(&value), appearance);
        }
    }

    #[test]
    fn a_missing_or_unknown_setting_follows_macos() {
        assert_eq!(
            Appearance::from_setting(&Value::Null),
            Appearance::SameAsMacOs
        );
        assert_eq!(
            Appearance::from_setting(&json!("sepia")),
            Appearance::SameAsMacOs
        );
    }

    #[test]
    fn same_as_macos_follows_macos() {
        assert_eq!(
            theme_mode(Appearance::SameAsMacOs, WindowAppearance::Dark),
            ThemeMode::Dark
        );
        assert_eq!(
            theme_mode(Appearance::SameAsMacOs, WindowAppearance::VibrantLight),
            ThemeMode::Light
        );
    }

    #[test]
    fn light_and_dark_ignore_macos() {
        assert_eq!(
            theme_mode(Appearance::Light, WindowAppearance::Dark),
            ThemeMode::Light
        );
        assert_eq!(
            theme_mode(Appearance::Dark, WindowAppearance::Light),
            ThemeMode::Dark
        );
    }
}
