use gpui::{App, Global, WindowAppearance};
use gpui_component::ThemeMode;
use gpui_kit_assets::IconName;
use serde_json::{Value, json};
use tako_platform::kept_text;

use crate::actions::{UseDarkAppearance, UseLightAppearance, UseSameAppearanceAsMacOs};
use crate::palette::registry::{PaletteAction, When};
use crate::theme;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    SameAsMacOs,
    Light,
    Dark,
}

pub const SETTING: &str = "appearance";

const LAST_APPEARANCE: &str = "last_appearance";

const KEYWORDS: &[&str] = &["theme", "color", "mode"];

pub const PALETTE_ACTIONS: &[PaletteAction] = &[
    PaletteAction {
        name: "Appearance: Same as macOS",
        keywords: KEYWORDS,
        icon: IconName::Contrast,
        when: When::Always,
        action: || Box::new(UseSameAppearanceAsMacOs),
    },
    PaletteAction {
        name: "Appearance: Light",
        keywords: KEYWORDS,
        icon: IconName::Contrast,
        when: When::Always,
        action: || Box::new(UseLightAppearance),
    },
    PaletteAction {
        name: "Appearance: Dark",
        keywords: KEYWORDS,
        icon: IconName::Contrast,
        when: When::Always,
        action: || Box::new(UseDarkAppearance),
    },
];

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

pub trait Memory {
    fn last(&self) -> Option<String>;
    fn keep(&self, appearance: &str);
}

pub struct MacMemory;

impl Memory for MacMemory {
    fn last(&self) -> Option<String> {
        kept_text::read(LAST_APPEARANCE)
    }

    fn keep(&self, appearance: &str) {
        kept_text::keep(LAST_APPEARANCE, appearance);
    }
}

struct KeptIn(Box<dyn Memory>);

impl Global for KeptIn {}

pub fn keep_in(memory: impl Memory + 'static, cx: &mut App) {
    cx.set_global(KeptIn(Box::new(memory)));
}

pub fn init(cx: &mut App) {
    cx.set_global(ChosenAppearance(last(cx)));
    apply(cx);
}

fn last(cx: &App) -> Appearance {
    cx.try_global::<KeptIn>()
        .and_then(|kept| kept.0.last())
        .map(|last| Appearance::from_setting(&json!(last)))
        .unwrap_or_default()
}

pub fn chosen(cx: &App) -> Appearance {
    cx.try_global::<ChosenAppearance>()
        .map(|chosen| chosen.0)
        .unwrap_or_default()
}

pub fn choose(appearance: Appearance, cx: &mut App) {
    cx.set_global(ChosenAppearance(appearance));
    if let Some(kept) = cx.try_global::<KeptIn>() {
        kept.0.keep(appearance.setting());
    }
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
    let chosen = chosen(cx);
    cx.set_window_appearance(forced_window_appearance(chosen));
    let mode = theme_mode(chosen, cx.window_appearance());
    theme::apply(mode, cx);
}

fn forced_window_appearance(appearance: Appearance) -> Option<WindowAppearance> {
    match appearance {
        Appearance::SameAsMacOs => None,
        Appearance::Light => Some(WindowAppearance::Light),
        Appearance::Dark => Some(WindowAppearance::Dark),
    }
}

#[cfg(test)]
mod tests {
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
