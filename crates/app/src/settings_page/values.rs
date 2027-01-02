use gpui::{App, SharedString};
use gpui_component::ThemeMode;
use serde_json::{Value, json};
use tako_crash::CrashReports;
use tako_protocol::storage::KeyPath;
use tako_protocol::syntax_themes;

use crate::appearance;
use crate::editor::ghost_prediction::setting as ghost_prediction;
use crate::editor::language_server::completion::setting as completion;
use crate::editor::language_server::line_details::setting as line_details;
use crate::flash_round;
use crate::menu_bar::setting as menu_bar_practice;
use crate::on_off::{self, OnOff};
use crate::practice_page::DRILLS_SETTING;
use crate::settings_page::labels;
use crate::settings_page::pictures::Picture;
use crate::settings_page::pictures::editor::Example;
use crate::settings_page::pictures::flash_round::Round;
use crate::settings_page::pictures::menu_bar::MenuPicture;
use crate::settings_page::pictures::no_ai_drill::Shelf;
use crate::settings_page::pictures::window::Looks;
use crate::theme;
use crate::theme::fonts::{DEFAULT_MONO_FONT, DEFAULT_UI_FONT, MONO_FONT_SETTING, UI_FONT_SETTING};
use crate::theme::syntax;

type Named = (&'static str, &'static str, Picture);

const APPEARANCES: [Named; 3] = [
    (
        "system",
        "Same as macOS",
        Picture::Window(Looks::SameAsMacos),
    ),
    ("light", "Light", Picture::Window(Looks::Light)),
    ("dark", "Dark", Picture::Window(Looks::Dark)),
];
const COMPLETIONS: [Named; 3] = [
    (
        "as_you_type",
        "As you type",
        Picture::Editor(Example::ListAsYouType),
    ),
    (
        "on_request",
        "Only with ⌃Space",
        Picture::Editor(Example::ListWithAKey),
    ),
    (OFF, labels::OFF, Picture::Editor(Example::NoList)),
];
const CRASH_REPORTS: [Named; 3] = [
    ("ask", "Ask each time", Picture::Crash(CrashReports::Ask)),
    ("always", "Always", Picture::Crash(CrashReports::Always)),
    ("never", "Never", Picture::Crash(CrashReports::Never)),
];
const OFF: &str = "off";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Appearance,
    MenuBarPractice,
    LightSyntaxTheme,
    DarkSyntaxTheme,
    Completion,
    InlayHints,
    SemanticColors,
    FlashRounds,
    GhostPrediction,
    NoAiDrills,
    CrashReports,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontPicker {
    Ui,
    Code,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub label: SharedString,
    pub value: Value,
    pub picture: Picture,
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

fn key(names: &[&str]) -> KeyPath {
    names.iter().map(|name| name.to_string()).collect()
}

impl Picker {
    pub fn id(self) -> &'static str {
        match self {
            Picker::Appearance => "pick-appearance",
            Picker::MenuBarPractice => "pick-menu-bar-practice",
            Picker::LightSyntaxTheme => "pick-light-syntax-theme",
            Picker::DarkSyntaxTheme => "pick-dark-syntax-theme",
            Picker::Completion => "pick-completion",
            Picker::InlayHints => "pick-inlay-hints",
            Picker::SemanticColors => "pick-semantic-colors",
            Picker::FlashRounds => "pick-flash-rounds",
            Picker::GhostPrediction => "pick-ghost-prediction",
            Picker::NoAiDrills => "pick-no-ai-drills",
            Picker::CrashReports => "pick-crash-reports",
        }
    }

    pub fn key(self) -> KeyPath {
        match self {
            Picker::Appearance => key(&[appearance::SETTING]),
            Picker::MenuBarPractice => menu_bar_practice::key(),
            Picker::LightSyntaxTheme => key(&[syntax_themes::SETTING, "light"]),
            Picker::DarkSyntaxTheme => key(&[syntax_themes::SETTING, "dark"]),
            Picker::Completion => key(&[completion::SETTING]),
            Picker::InlayHints => key(&[line_details::INLAY_HINTS]),
            Picker::SemanticColors => key(&[line_details::SEMANTIC_COLORS]),
            Picker::FlashRounds => key(&[flash_round::SETTING]),
            Picker::GhostPrediction => key(&[ghost_prediction::SETTING]),
            Picker::NoAiDrills => key(&[DRILLS_SETTING]),
            Picker::CrashReports => key(&[CrashReports::KEY]),
        }
    }

    pub fn choices(self, cx: &App) -> Vec<Choice> {
        match self {
            Picker::Appearance => named_choices(&APPEARANCES),
            Picker::Completion => named_choices(&COMPLETIONS),
            Picker::CrashReports => named_choices(&CRASH_REPORTS),
            Picker::LightSyntaxTheme => theme_choices(ThemeMode::Light, cx),
            Picker::DarkSyntaxTheme => theme_choices(ThemeMode::Dark, cx),
            Picker::InlayHints => lines_off_and_on(Example::NoInlayHints, Example::InlayHints),
            Picker::SemanticColors => {
                lines_off_and_on(Example::NoSemanticColors, Example::SemanticColors)
            }
            Picker::FlashRounds => off_and_on(
                Picture::FlashRound(Round::Never),
                Picture::FlashRound(Round::Offered),
            ),
            Picker::MenuBarPractice => off_and_on(
                Picture::MenuBar(MenuPicture::WithoutPractice),
                Picture::MenuBar(MenuPicture::WithPractice),
            ),
            Picker::GhostPrediction => lines_off_and_on(Example::NoGhost, Example::Ghost),
            Picker::NoAiDrills => off_and_on(
                Picture::NoAiDrill(Shelf::WithoutDrills),
                Picture::NoAiDrill(Shelf::WithADrill),
            ),
        }
    }

    pub fn shown(self, value: Option<&Value>, cx: &App) -> Shown<Option<SharedString>> {
        match self {
            Picker::Appearance => named(&APPEARANCES, value),
            Picker::CrashReports => named(&CRASH_REPORTS, value),
            Picker::Completion => match value {
                Some(Value::Bool(false)) => Shown::fine(Some(labels::OFF.into())),
                value => named(&COMPLETIONS, value),
            },
            Picker::LightSyntaxTheme => syntax_theme(ThemeMode::Light, value, cx),
            Picker::DarkSyntaxTheme => syntax_theme(ThemeMode::Dark, value, cx),
            Picker::InlayHints | Picker::SemanticColors | Picker::NoAiDrills => is_on(value, false),
            Picker::MenuBarPractice | Picker::FlashRounds | Picker::GhostPrediction => {
                is_on(value, true)
            }
        }
    }
}

impl FontPicker {
    pub fn id(self) -> &'static str {
        match self {
            FontPicker::Ui => "pick-ui-font",
            FontPicker::Code => "pick-code-font",
        }
    }

    pub fn key(self) -> KeyPath {
        match self {
            FontPicker::Ui => key(&[UI_FONT_SETTING]),
            FontPicker::Code => key(&[MONO_FONT_SETTING]),
        }
    }

    pub fn sample(self) -> &'static str {
        match self {
            FontPicker::Ui => "Aa  An arm writes a line. You write the next.",
            FontPicker::Code => "0O 1lI {} => != ~/repos",
        }
    }

    pub fn in_use(self, cx: &App) -> SharedString {
        let fonts = theme::chosen_fonts(cx);
        match self {
            FontPicker::Ui => fonts.ui,
            FontPicker::Code => fonts.mono,
        }
    }

    pub fn shown(self, value: Option<&Value>, cx: &App) -> Shown<SharedString> {
        let default = match self {
            FontPicker::Ui => DEFAULT_UI_FONT,
            FontPicker::Code => DEFAULT_MONO_FONT,
        };
        font(value, &self.in_use(cx), default)
    }
}

fn named_choices(choices: &[Named]) -> Vec<Choice> {
    choices
        .iter()
        .map(|(value, label, picture)| Choice {
            label: (*label).into(),
            value: json!(value),
            picture: picture.clone(),
        })
        .collect()
}

fn lines_off_and_on(off: Example, on: Example) -> Vec<Choice> {
    off_and_on(Picture::Editor(off), Picture::Editor(on))
}

fn off_and_on(off: Picture, on: Picture) -> Vec<Choice> {
    [(labels::OFF, false, off), (labels::ON, true, on)]
        .into_iter()
        .map(|(label, is_on, picture)| Choice {
            label: label.into(),
            value: json!(is_on),
            picture,
        })
        .collect()
}

fn is_on(value: Option<&Value>, by_default: bool) -> Shown<Option<SharedString>> {
    let label = |is_on: bool| Some(if is_on { labels::ON } else { labels::OFF }.into());
    match (on_off::read(value), value) {
        (OnOff::Is(is_on), _) => Shown::fine(label(is_on)),
        (OnOff::CantRead, Some(value)) => Shown::with_problem(None, labels::cant_read(value)),
        _ => Shown::fine(label(by_default)),
    }
}

fn named(choices: &[Named], value: Option<&Value>) -> Shown<Option<SharedString>> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Shown::fine(Some(choices[0].1.into()));
    };
    let named = choices
        .iter()
        .find(|(name, ..)| value.as_str() == Some(name));
    match named {
        Some((_, label, _)) => Shown::fine(Some((*label).into())),
        None => Shown::with_problem(None, labels::cant_read(value)),
    }
}

fn font(value: Option<&Value>, in_use: &SharedString, default: &str) -> Shown<SharedString> {
    let asked = value.and_then(Value::as_str).map(str::trim);
    match (asked, value) {
        (Some(asked), _) if !asked.is_empty() && asked != in_use.as_ref() => {
            Shown::with_problem(asked.to_string().into(), labels::not_on_this_mac(asked))
        }
        (None, Some(value)) if !value.is_null() => {
            Shown::with_problem(default.to_string().into(), labels::cant_read(value))
        }
        _ => Shown::fine(in_use.clone()),
    }
}

fn theme_choices(mode: ThemeMode, cx: &App) -> Vec<Choice> {
    syntax::chosen(cx)
        .names(mode)
        .into_iter()
        .map(|name| Choice {
            value: json!(name),
            label: name.clone().into(),
            picture: Picture::SyntaxTheme {
                mode,
                name: name.into(),
            },
        })
        .collect()
}

fn syntax_theme(mode: ThemeMode, value: Option<&Value>, cx: &App) -> Shown<Option<SharedString>> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Shown::fine(Some(syntax::TAKO.into()));
    };
    let Some(asked) = value.as_str() else {
        return Shown::with_problem(None, labels::cant_read(value));
    };
    if syntax::chosen(cx).named(mode, asked).is_some() {
        Shown::fine(Some(asked.to_string().into()))
    } else {
        Shown::with_problem(None, labels::no_such_theme(asked))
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
        assert_eq!(named(&APPEARANCES, None).now, Some("Same as macOS".into()));
        let null = named(&COMPLETIONS, Some(&Value::Null));
        assert_eq!(null.now, Some("As you type".into()));
        assert_eq!(is_on(None, true).now, Some(labels::ON.into()));
        assert_eq!(is_on(None, false).now, Some(labels::OFF.into()));
    }

    #[test]
    fn a_value_tako_cant_read_picks_nothing_and_says_so() {
        for value in [json!("sometimes"), json!(3), json!(true)] {
            let shown = named(&COMPLETIONS, Some(&value));
            assert!(shown.now.is_none() && is_a_problem(&shown), "{value}");
        }
        let shown = is_on(Some(&json!("of")), true);
        assert!(shown.now.is_none() && is_a_problem(&shown));
    }

    #[test]
    fn a_font_that_isnt_there_shows_its_name_and_says_so() {
        let inter: SharedString = "Inter".into();
        let shown = |value: Value| font(Some(&value), &inter, DEFAULT_UI_FONT);
        assert!(is_a_problem(&shown(json!("Comic Mono"))));
        assert_eq!(shown(json!("Comic Mono")).now, "Comic Mono");
        assert!(is_a_problem(&shown(json!(12))));
        assert_eq!(shown(json!(12)).now, "Inter");
        for fine in [json!(" Inter "), json!(""), Value::Null] {
            assert!(!is_a_problem(&shown(fine.clone())), "{fine}");
        }
    }
}
