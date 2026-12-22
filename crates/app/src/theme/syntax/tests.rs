use std::fs;

use gpui::{FontStyle, FontWeight, Hsla};
use gpui_component::Rope;
use gpui_component::highlighter::{HighlightTheme, SyntaxHighlighter};
use tako_protocol::syntax_themes::folder;

use super::*;
use crate::theme::contrast::{AA_TEXT, ratio};
use crate::theme::hsla;
use crate::theme::palette::{Color, DARK, LIGHT, Palette};

const MODES: [(ThemeMode, &Palette); 2] = [(ThemeMode::Light, &LIGHT), (ThemeMode::Dark, &DARK)];
const LOWEST_ON_A_CHANGED_WORD: f32 = 3.7;

fn color(hex: &str) -> Color {
    Color(u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap())
}

fn colors(theme: &SyntaxTheme) -> Vec<(&str, Color)> {
    let names = theme.style.syntax.iter();
    names
        .map(|(name, style)| {
            let hex = style.as_ref().unwrap().color.as_ref().unwrap();
            (name.as_str(), color(hex.as_str()))
        })
        .collect()
}

fn palette(theme: &SyntaxTheme) -> &'static Palette {
    match theme.appearance {
        Appearance::Light => &LIGHT,
        Appearance::Dark => &DARK,
    }
}

fn mode(theme: &SyntaxTheme) -> ThemeMode {
    match theme.appearance {
        Appearance::Light => ThemeMode::Light,
        Appearance::Dark => ThemeMode::Dark,
    }
}

fn picked(light: &str, dark: &str) -> SyntaxThemes {
    SyntaxThemes {
        picked: Picked {
            light: light.to_string(),
            dark: dark.to_string(),
        },
        yours: Yours::default(),
    }
}

fn shown(themes: &SyntaxThemes, mode: ThemeMode, name: &str) -> Option<Hsla> {
    themes.style(mode).syntax.style(name)?.color
}

fn lowest_contrast(colors: &[(&str, Color)], backgrounds: &[Color]) -> f32 {
    let pairs = colors
        .iter()
        .flat_map(|(_, color)| backgrounds.iter().map(|on| ratio(*color, *on)));
    pairs.fold(f32::INFINITY, f32::min)
}

fn code_backgrounds(palette: &Palette) -> [Color; 7] {
    [
        palette.background,
        palette.raised,
        palette.subtle,
        palette.fill,
        palette.ice,
        palette.success_box,
        palette.error_box,
    ]
}

fn changed_words(palette: &Palette) -> [Color; 2] {
    [palette.added_word, palette.removed_word]
}

#[test]
fn the_built_in_themes_are_the_ones_the_design_names() {
    let themes: Vec<_> = built_in::themes()
        .iter()
        .map(|theme| (theme.name.as_str(), theme.appearance))
        .collect();
    let expected = [
        ("tako", Appearance::Light),
        ("tako", Appearance::Dark),
        ("GitHub", Appearance::Light),
        ("GitHub", Appearance::Dark),
        ("Light+", Appearance::Light),
        ("Dark+", Appearance::Dark),
        ("Catppuccin Mocha", Appearance::Dark),
    ];
    assert_eq!(themes, expected);
}

#[test]
fn the_view_gets_each_color_of_each_built_in_theme() {
    for theme in built_in::themes() {
        let themes = picked(&theme.name, &theme.name);
        for (name, color) in colors(theme) {
            let shown = shown(&themes, mode(theme), name);
            assert_eq!(shown, Some(hsla(color)), "{}: {name}", theme.name);
        }
    }
}

#[test]
fn every_built_in_color_passes_aa_on_the_backgrounds_code_sits_on() {
    for theme in built_in::themes() {
        let lowest = lowest_contrast(&colors(theme), &code_backgrounds(palette(theme)));
        assert!(lowest >= AA_TEXT, "{}: {lowest:.2}", theme.name);
    }
}

#[test]
fn the_colors_of_tako_pass_aa_on_a_changed_word_too() {
    for theme in built_in::themes() {
        let lowest = lowest_contrast(&colors(theme), &changed_words(palette(theme)));
        let needed = match theme.name.as_str() {
            TAKO => AA_TEXT,
            _ => LOWEST_ON_A_CHANGED_WORD,
        };
        assert!(lowest >= needed, "{}: {lowest:.2}", theme.name);
    }
}

#[test]
fn a_name_the_theme_leaves_out_keeps_the_text_color() {
    for (mode, _) in MODES {
        let themes = SyntaxThemes::default();
        assert_eq!(shown(&themes, mode, "variable"), None);
        assert_eq!(shown(&themes, mode, "constant"), None);
    }
}

#[test]
fn a_tag_in_tsx_has_the_color_of_a_type() {
    let code = "const row = <div />\n";
    let start = code.find("div").unwrap();
    let mut highlighter = SyntaxHighlighter::new("tsx");
    highlighter.update(None, &Rope::from(code), None);
    let themes = SyntaxThemes::default();
    for (mode, _) in MODES {
        let mut theme = (*HighlightTheme::default_light()).clone();
        theme.style = themes.style(mode);
        let styles = highlighter.styles(&(0..code.len()), &theme);
        let (_, tag) = styles
            .iter()
            .find(|(range, _)| *range == (start..start + 3))
            .unwrap();
        assert_eq!(tag.color, shown(&themes, mode, "type"));
    }
}

#[test]
fn the_setting_picks_one_theme_for_each_mode() {
    let from = |values: Value| Picked::from_settings(&values);
    assert_eq!(from(json!({})), Picked::default());
    assert_eq!(from(json!({"syntax_theme": "GitHub"})), Picked::default());
    assert_eq!(
        from(json!({"syntax_theme": {"dark": "Catppuccin Mocha", "light": 4}})),
        picked("tako", "Catppuccin Mocha").picked
    );
}

#[test]
fn an_unknown_theme_or_the_wrong_mode_shows_the_theme_of_tako() {
    let tako = SyntaxThemes::default();
    let other = picked("Dark+", "Gone");
    for (mode, _) in MODES {
        assert_eq!(other.style(mode), tako.style(mode));
    }
}

const TWO_THEMES: &str = r##"{
    "themes": [
        {
            "name": "GitHub",
            "appearance": "light",
            "style": { "syntax": { "keyword": { "color": "#112233" } } }
        },
        {
            "name": "Mine",
            "appearance": "dark",
            "style": {
                "syntax": {
                    "comment.doc": { "color": "#445566", "font_style": "oblique", "font_weight": 650 },
                    "string": null,
                    "unknown": { "color": "#778899" }
                }
            }
        }
    ]
}"##;

#[test]
fn your_own_theme_wins_over_a_built_in_one() {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir(folder(home.path())).unwrap();
    fs::write(folder(home.path()).join("mine.json"), TWO_THEMES).unwrap();
    let themes = SyntaxThemes {
        yours: Yours::default().read_again(home.path()),
        ..picked("GitHub", "Mine")
    };
    let (light, dark) = (ThemeMode::Light, ThemeMode::Dark);
    assert_eq!(
        shown(&themes, light, "keyword"),
        Some(hsla(color("112233")))
    );
    assert_eq!(shown(&themes, light, "string"), None);
    assert_eq!(shown(&themes, dark, "string"), None);
    let comment = themes.style(dark).syntax.style("comment.doc").unwrap();
    assert_eq!(comment.color, Some(hsla(color("445566"))));
    assert_eq!(comment.font_style, Some(FontStyle::Italic));
    assert_eq!(comment.font_weight, Some(FontWeight::BOLD));
}
