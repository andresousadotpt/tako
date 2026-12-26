use gpui::{App, SharedString};
use gpui_component::ThemeMode;
use serde_json::{Value, json};
use tako_protocol::storage::KeyPath;
use tako_protocol::syntax_themes;

use crate::appearance;
use crate::editor::ghost_prediction::setting as ghost_prediction;
use crate::editor::language_server::completion::setting as completion;
use crate::editor::language_server::line_details::setting as line_details;
use crate::on_off::{self, OnOff};
use crate::settings_page::labels;
use crate::theme;
use crate::theme::fonts::{
    self, DEFAULT_MONO_FONT, DEFAULT_UI_FONT, MONO_FONT_SETTING, UI_FONT_SETTING,
};
use crate::theme::syntax;

const APPEARANCES: [(&str, &str); 3] = [
    ("system", "Same as macOS"),
    ("light", "Light"),
    ("dark", "Dark"),
];
const COMPLETIONS: [(&str, &str); 3] = [
    ("as_you_type", "As you type"),
    ("on_request", "Only with ⌃Space"),
    ("off", labels::OFF),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Appearance,
    UiFont,
    CodeFont,
    LightSyntaxTheme,
    DarkSyntaxTheme,
    Completion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    InlayHints,
    SemanticColors,
    GhostPrediction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub label: SharedString,
    pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown<T> {
    pub now: T,
    pub problem: Option<String>,
}

impl<T> Shown<T> {
    fn fine(now: T) -> Shown<T> {
        Shown { now, problem: None }
    }

    fn with_problem(now: T, problem: String) -> Shown<T> {
        Shown {
            now,
            problem: Some(problem),
        }
    }
}

impl Choice {
    fn named(name: impl Into<SharedString>) -> Choice {
        let label = name.into();
        Choice {
            value: json!(label.as_ref()),
            label,
        }
    }
}

fn key(names: &[&str]) -> KeyPath {
    names.iter().map(|name| name.to_string()).collect()
}

impl Picker {
    pub fn id(self) -> &'static str {
        match self {
            Picker::Appearance => "pick-appearance",
            Picker::UiFont => "pick-ui-font",
            Picker::CodeFont => "pick-code-font",
            Picker::LightSyntaxTheme => "pick-light-syntax-theme",
            Picker::DarkSyntaxTheme => "pick-dark-syntax-theme",
            Picker::Completion => "pick-completion",
        }
    }

    pub fn key(self) -> KeyPath {
        match self {
            Picker::Appearance => key(&[appearance::SETTING]),
            Picker::UiFont => key(&[UI_FONT_SETTING]),
            Picker::CodeFont => key(&[MONO_FONT_SETTING]),
            Picker::LightSyntaxTheme => key(&[syntax_themes::SETTING, "light"]),
            Picker::DarkSyntaxTheme => key(&[syntax_themes::SETTING, "dark"]),
            Picker::Completion => key(&[completion::SETTING]),
        }
    }

    pub fn search_hint(self) -> Option<&'static str> {
        matches!(self, Picker::UiFont | Picker::CodeFont).then_some(labels::SEARCH_FONTS)
    }

    pub fn choices(self, cx: &App) -> Vec<Choice> {
        match self {
            Picker::Appearance => fixed_choices(&APPEARANCES),
            Picker::Completion => fixed_choices(&COMPLETIONS),
            Picker::UiFont | Picker::CodeFont => fonts::to_pick_from(cx)
                .into_iter()
                .map(Choice::named)
                .collect(),
            Picker::LightSyntaxTheme => theme_choices(ThemeMode::Light, cx),
            Picker::DarkSyntaxTheme => theme_choices(ThemeMode::Dark, cx),
        }
    }

    pub fn shown(self, value: Option<&Value>, cx: &App) -> Shown<SharedString> {
        match self {
            Picker::Appearance => fixed(&APPEARANCES, value),
            Picker::Completion => match value {
                Some(Value::Bool(false)) => Shown::fine(labels::OFF.into()),
                value => fixed(&COMPLETIONS, value),
            },
            Picker::UiFont => font(value, &theme::chosen_fonts(cx).ui, DEFAULT_UI_FONT),
            Picker::CodeFont => font(value, &theme::chosen_fonts(cx).mono, DEFAULT_MONO_FONT),
            Picker::LightSyntaxTheme => syntax_theme(ThemeMode::Light, value, cx),
            Picker::DarkSyntaxTheme => syntax_theme(ThemeMode::Dark, value, cx),
        }
    }
}

impl Switch {
    pub fn id(self) -> &'static str {
        match self {
            Switch::InlayHints => "switch-inlay-hints",
            Switch::SemanticColors => "switch-semantic-colors",
            Switch::GhostPrediction => "switch-ghost-prediction",
        }
    }

    pub fn key(self) -> KeyPath {
        match self {
            Switch::InlayHints => key(&[line_details::INLAY_HINTS]),
            Switch::SemanticColors => key(&[line_details::SEMANTIC_COLORS]),
            Switch::GhostPrediction => key(&[ghost_prediction::SETTING]),
        }
    }

    fn is_on_by_default(self) -> bool {
        self == Switch::GhostPrediction
    }

    pub fn shown(self, value: Option<&Value>) -> Shown<bool> {
        match (on_off::read(value), value) {
            (OnOff::Is(is_on), _) => Shown::fine(is_on),
            (OnOff::CantRead, Some(value)) => Shown::with_problem(false, labels::cant_read(value)),
            _ => Shown::fine(self.is_on_by_default()),
        }
    }
}

fn is_not_set(value: Option<&Value>) -> bool {
    matches!(value, None | Some(Value::Null))
}

fn fixed_choices(choices: &[(&'static str, &'static str)]) -> Vec<Choice> {
    choices
        .iter()
        .map(|(value, label)| Choice {
            label: (*label).into(),
            value: json!(value),
        })
        .collect()
}

fn fixed(choices: &[(&'static str, &'static str)], value: Option<&Value>) -> Shown<SharedString> {
    let default = choices[0].1;
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Shown::fine(default.into());
    };
    let named = choices
        .iter()
        .find(|(name, _)| value.as_str() == Some(name));
    match named {
        Some((_, label)) => Shown::fine((*label).into()),
        None => Shown::with_problem(default.into(), labels::cant_read(value)),
    }
}

fn font(value: Option<&Value>, in_use: &SharedString, default: &str) -> Shown<SharedString> {
    let now = in_use.clone();
    let asked = value.and_then(Value::as_str).map(str::trim);
    match (asked, value) {
        (Some(asked), _) if !asked.is_empty() && asked != in_use.as_ref() => {
            Shown::with_problem(now, labels::not_on_this_mac(asked))
        }
        (None, Some(value)) if !value.is_null() => {
            Shown::with_problem(default.to_string().into(), labels::cant_read(value))
        }
        _ => Shown::fine(now),
    }
}

fn theme_choices(mode: ThemeMode, cx: &App) -> Vec<Choice> {
    syntax::chosen(cx)
        .names(mode)
        .into_iter()
        .map(Choice::named)
        .collect()
}

fn syntax_theme(mode: ThemeMode, value: Option<&Value>, cx: &App) -> Shown<SharedString> {
    if is_not_set(value) {
        return Shown::fine(syntax::TAKO.into());
    }
    let asked = value.and_then(Value::as_str);
    match (asked, value) {
        (Some(asked), _)
            if syntax::chosen(cx)
                .names(mode)
                .iter()
                .any(|name| name == asked) =>
        {
            Shown::fine(asked.to_string().into())
        }
        (Some(asked), _) => Shown::with_problem(syntax::TAKO.into(), labels::no_such_theme(asked)),
        (None, value) => Shown::with_problem(
            syntax::TAKO.into(),
            labels::cant_read(value.unwrap_or(&Value::Null)),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_a_problem<T>(shown: &Shown<T>) -> bool {
        shown.problem.is_some()
    }

    #[test]
    fn a_missing_value_shows_the_default() {
        assert_eq!(fixed(&APPEARANCES, None).now, "Same as macOS");
        assert_eq!(fixed(&COMPLETIONS, Some(&Value::Null)).now, "As you type");
        assert!(Switch::GhostPrediction.shown(None).now);
        assert!(!Switch::InlayHints.shown(None).now);
    }

    #[test]
    fn a_value_tako_cant_read_says_so() {
        for value in [json!("sometimes"), json!(3), json!(true)] {
            let shown = fixed(&COMPLETIONS, Some(&value));
            assert_eq!(shown.now, "As you type");
            assert!(is_a_problem(&shown), "{value}");
        }
        let shown = Switch::GhostPrediction.shown(Some(&json!("of")));
        assert!(!shown.now && is_a_problem(&shown));
    }

    #[test]
    fn a_font_that_isnt_there_says_so_and_shows_the_one_in_use() {
        let inter: SharedString = "Inter".into();
        let shown = |value: Value| font(Some(&value), &inter, DEFAULT_UI_FONT);
        assert!(is_a_problem(&shown(json!("Comic Mono"))));
        assert_eq!(shown(json!("Comic Mono")).now, "Inter");
        assert!(is_a_problem(&shown(json!(12))));
        for fine in [json!(" Inter "), json!(""), Value::Null] {
            assert!(!is_a_problem(&shown(fine.clone())), "{fine}");
        }
    }
}
