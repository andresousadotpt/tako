mod built_in;
mod markdown;
mod more_names;
mod yours;

use std::path::PathBuf;

use gpui::{App, AppContext, Global, Task};
use gpui_component::ThemeMode;
use gpui_component::highlighter::{HighlightThemeStyle, SyntaxColors};
use serde_json::{Map, Value, json};
use tako_protocol::syntax_themes::{Appearance, FontStyle, NameStyle, SETTING, SyntaxTheme};

use crate::theme;
use crate::theme::syntax::yours::Yours;

pub const TAKO: &str = "tako";
const LIGHTEST: f32 = 100.;
const HEAVIEST: f32 = 900.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    light: String,
    dark: String,
}

impl Default for Picked {
    fn default() -> Picked {
        Picked {
            light: TAKO.to_string(),
            dark: TAKO.to_string(),
        }
    }
}

impl Picked {
    pub fn from_settings(values: &Value) -> Picked {
        let name = |mode: &str| {
            let picked = values.get(SETTING)?.get(mode)?.as_str()?;
            Some(picked.to_string())
        };
        let default = Picked::default();
        Picked {
            light: name("light").unwrap_or(default.light),
            dark: name("dark").unwrap_or(default.dark),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SyntaxThemes {
    picked: Picked,
    yours: Yours,
}

impl Global for SyntaxThemes {}

struct TakoHome(PathBuf);

impl Global for TakoHome {}

pub fn register_takos_queries() {
    markdown::register();
    more_names::register();
}

pub fn read_yours_from(home: PathBuf, cx: &mut App) {
    cx.set_global(TakoHome(home));
}

pub fn chosen(cx: &App) -> SyntaxThemes {
    cx.try_global::<SyntaxThemes>().cloned().unwrap_or_default()
}

pub fn load(picked: Picked, cx: &mut App) -> Task<()> {
    let home = cx.try_global::<TakoHome>().map(|home| home.0.clone());
    let last = chosen(cx).yours;
    let reading =
        cx.background_spawn(
            async move { home.map(|home| last.read_again(&home)).unwrap_or_default() },
        );
    cx.spawn(async move |cx| {
        let yours = reading.await;
        cx.update(|cx| theme::choose_syntax_themes(SyntaxThemes { picked, yours }, cx));
    })
}

impl SyntaxThemes {
    pub fn style(&self, mode: ThemeMode) -> HighlightThemeStyle {
        let mut style = HighlightThemeStyle::default();
        style.syntax = self.theme(mode).map(library_colors).unwrap_or_default();
        style
    }

    pub fn names(&self, mode: ThemeMode) -> Vec<String> {
        let appearance = match mode {
            ThemeMode::Light => Appearance::Light,
            ThemeMode::Dark => Appearance::Dark,
        };
        let mut names: Vec<String> = built_in::themes()
            .iter()
            .chain(self.yours.themes())
            .filter(|theme| theme.appearance == appearance)
            .map(|theme| theme.name.clone())
            .collect();
        names.sort_by_cached_key(|name| (name != TAKO, name.to_lowercase()));
        names.dedup();
        names
    }

    fn theme(&self, mode: ThemeMode) -> Option<&SyntaxTheme> {
        let (appearance, picked) = match mode {
            ThemeMode::Light => (Appearance::Light, &self.picked.light),
            ThemeMode::Dark => (Appearance::Dark, &self.picked.dark),
        };
        let is_named =
            |theme: &&SyntaxTheme, name: &str| theme.appearance == appearance && theme.name == name;
        let built_in = built_in::themes().iter();
        self.yours
            .themes()
            .chain(built_in.clone())
            .find(|theme| is_named(theme, picked))
            .or_else(|| built_in.clone().find(|theme| is_named(theme, TAKO)))
    }
}

fn library_colors(theme: &SyntaxTheme) -> SyntaxColors {
    let colors: Map<String, Value> = theme
        .style
        .syntax
        .iter()
        .filter_map(|(name, style)| Some((library_name(name), library_style(style.as_ref()?))))
        .collect();
    serde_json::from_value(Value::Object(colors)).unwrap_or_default()
}

fn library_name(name: &str) -> String {
    match name {
        "comment.doc" => "comment_doc".to_string(),
        _ => name.to_string(),
    }
}

fn library_style(style: &NameStyle) -> Value {
    let font_style = style.font_style.map(|font_style| match font_style {
        FontStyle::Normal => "normal",
        FontStyle::Italic | FontStyle::Oblique => "italic",
    });
    let font_weight = style
        .font_weight
        .map(|weight| (weight.clamp(LIGHTEST, HEAVIEST) / 100.).round() as u16 * 100);
    json!({
        "color": style.color.as_ref().map(|color| color.as_str()),
        "font_style": font_style,
        "font_weight": font_weight,
    })
}

#[cfg(test)]
mod tests;
