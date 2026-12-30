use std::collections::BTreeSet;
use std::fs;

use gpui::{FontStyle, FontWeight, HighlightStyle, Hsla};
use gpui_component::Rope;
use gpui_component::highlighter::{HighlightTheme, LanguageRegistry, SyntaxHighlighter};
use tako_protocol::syntax_themes::folder;

use super::*;
use crate::theme::contrast::{AA_TEXT, ratio};
use crate::theme::hsla;
use crate::theme::palette::{Color, DARK, LIGHT, Palette};

const MODES: [(ThemeMode, &Palette); 2] = [(ThemeMode::Light, &LIGHT), (ThemeMode::Dark, &DARK)];
const LOWEST_ON_A_CHANGED_WORD: f32 = 3.7;
const LOWEST_ON_THE_SAME_SYMBOL: f32 = 4.2;

fn color(hex: &str) -> Color {
    Color(u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap())
}

fn colors(theme: &SyntaxTheme) -> Vec<(&str, Color)> {
    let names = theme.style.syntax.iter();
    names
        .filter_map(|(name, style)| {
            let hex = style.as_ref()?.color.as_ref()?;
            Some((name.as_str(), color(hex.as_str())))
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

fn style_of(
    text: &str,
    code: &str,
    language: &str,
    themes: &SyntaxThemes,
    mode: ThemeMode,
) -> HighlightStyle {
    let start = code.find(text).unwrap();
    let mut highlighter = SyntaxHighlighter::new(language);
    highlighter.update(None, &Rope::from(code), None);
    let mut theme = (*HighlightTheme::default_light()).clone();
    theme.style = themes.style(mode);
    let styles = highlighter.styles(&(0..code.len()), &theme);
    let (_, style) = styles
        .iter()
        .find(|(range, _)| range.contains(&start))
        .unwrap();
    *style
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
fn the_colors_of_tako_pass_aa_on_the_same_symbol_too() {
    for theme in built_in::themes() {
        let lit = [palette(theme).nav_highlight];
        let lowest = lowest_contrast(&colors(theme), &lit);
        let needed = match theme.name.as_str() {
            TAKO => AA_TEXT,
            _ => LOWEST_ON_THE_SAME_SYMBOL,
        };
        assert!(lowest >= needed, "{}: {lowest:.2}", theme.name);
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
fn a_theme_you_name_gives_its_own_colors() {
    let themes = SyntaxThemes::default();
    for (mode, _) in MODES {
        let tako = themes.named(mode, TAKO).unwrap();
        assert_eq!(
            style_of_name(tako, "keyword").color,
            shown(&themes, mode, "keyword")
        );
        assert_eq!(style_of_name(tako, "variable"), HighlightStyle::default());
        assert!(themes.named(mode, "Neon").is_none());
    }
    assert!(themes.named(ThemeMode::Dark, "Light+").is_none());
}

#[test]
fn a_tag_in_tsx_has_the_color_of_a_type() {
    let code = "const row = <div />\n";
    let themes = SyntaxThemes::default();
    for (mode, _) in MODES {
        let tag = style_of("div", code, "tsx", &themes, mode);
        assert_eq!(tag.color, shown(&themes, mode, "type"));
    }
}

#[test]
fn a_component_in_tsx_has_the_color_of_a_tag() {
    register_takos_queries();
    let code = "const row = <Banner><Menu.Item /><div /></Banner>\n";
    let themes = SyntaxThemes::default();
    for (mode, _) in MODES {
        let color = |text: &str| style_of(text, code, "tsx", &themes, mode).color;
        for name in ["Banner>", "Menu", "Item", "Banner>\n"] {
            assert_eq!(color(name), color("div"), "{name}");
        }
    }
}

#[test]
fn rust_numbers_and_self_have_the_color_of_a_number_and_a_keyword() {
    register_takos_queries();
    let code = "fn wait(&self) -> f64 { self.base * 2u32 * 0.5 + from_secs(17) }\n";
    let themes = SyntaxThemes::default();
    for (mode, _) in MODES {
        let color = |text: &str| style_of(text, code, "rust", &themes, mode).color;
        for number in ["2u32", "0.5", "17"] {
            assert_eq!(color(number), shown(&themes, mode, "number"), "{number}");
        }
        for word in ["self)", "self.base"] {
            assert_eq!(color(word), shown(&themes, mode, "keyword"), "{word}");
        }
        assert_eq!(color("from_secs"), shown(&themes, mode, "function"));
        assert_eq!(color("base"), None);
    }
}

#[test]
fn a_rust_type_you_import_has_the_color_of_a_type() {
    register_takos_queries();
    let code = "use std::time::Duration;\nuse crate::retry::{Backoff, MAX_DELAY, wait};\n";
    let themes = SyntaxThemes::default();
    for (mode, _) in MODES {
        let color = |text: &str| style_of(text, code, "rust", &themes, mode).color;
        for name in ["Duration", "Backoff"] {
            assert_eq!(color(name), shown(&themes, mode, "type"), "{name}");
        }
        for name in ["MAX_DELAY", "wait"] {
            assert_eq!(color(name), None, "{name}");
        }
    }
}

#[test]
fn a_function_with_no_body_has_the_color_of_a_function() {
    register_takos_queries();
    let themes = SyntaxThemes::default();
    let lines = [
        ("typescript", "function wait(ms: number): Promise<void>\n"),
        ("typescript", "function wait(ms: number): Promise<void>"),
        ("typescript", "export async function wait<T>("),
        ("tsx", "export async function wait<T>("),
        ("rust", "    fn wait(&self, attempt: u32) -> Duration {"),
        ("rust", "pub async fn wait<T>("),
    ];
    for (mode, _) in MODES {
        for (language, line) in lines {
            let name = style_of("wait", line, language, &themes, mode);
            assert_eq!(name.color, shown(&themes, mode, "function"), "{line}");
        }
    }
}

const MARKDOWN: &str = "\
# Heading

- **strong** and *slanted*, see [the *guide*](https://example.com \"Guide\")

> quoted `span`

```ts
const key = a *b* c
```

1. **[in bold](docs/a.md)**
";

fn markdown_style(text: &str, themes: &SyntaxThemes, mode: ThemeMode) -> HighlightStyle {
    register_takos_queries();
    style_of(text, MARKDOWN, "markdown", themes, mode)
}

#[test]
fn markdown_has_bold_italic_blue_and_gray_text() {
    let tako = SyntaxThemes::default();
    for (mode, _) in MODES {
        let style = |text: &str| markdown_style(text, &tako, mode);
        let color = |name: &str| shown(&tako, mode, name);
        let (gray, blue, green) = (color("comment"), color("function"), color("string"));
        for bold in ["Heading", "strong", "in bold"] {
            assert_eq!(style(bold).font_weight, Some(FontWeight::BOLD), "{bold}");
        }
        for italic in ["slanted", "guide"] {
            assert_eq!(
                style(italic).font_style,
                Some(FontStyle::Italic),
                "{italic}"
            );
        }
        for mark in [
            "#", "- ", "**strong", "*slanted", "> ", "`span", "```", "ts\n", "1.", "https",
        ] {
            let style = style(mark);
            assert_eq!(style.color, gray, "{mark}");
            assert!(
                matches!(style.font_weight, None | Some(FontWeight::NORMAL)),
                "{mark}"
            );
        }
        for text in [
            "Heading", "strong", "and ", "quoted", "[the", "](https", "key",
        ] {
            assert_eq!(style(text).color, None, "{text}");
        }
        assert_eq!(style("the ").color, blue);
        assert_eq!(style("in bold").color, blue);
        assert_eq!(style("span").color, green);
        assert_eq!(style("const").color, color("keyword"));
    }
}

#[test]
fn every_built_in_theme_shows_bold_and_italic_markdown() {
    for theme in built_in::themes() {
        let themes = picked(&theme.name, &theme.name);
        let style = |text: &str| markdown_style(text, &themes, mode(theme));
        for bold in ["Heading", "strong"] {
            let weight = style(bold).font_weight.unwrap_or_default();
            assert!(weight >= FontWeight::BOLD, "{}: {bold}", theme.name);
        }
        let slanted = style("slanted").font_style;
        assert_eq!(slanted, Some(FontStyle::Italic), "{}", theme.name);
    }
}

#[test]
fn no_other_language_uses_the_names_of_markdown() {
    register_takos_queries();
    let languages = LanguageRegistry::singleton();
    let queries = |is_markdown: bool| {
        let names = languages.languages().into_iter();
        names
            .filter(move |name| name.starts_with("markdown") == is_markdown)
            .filter_map(|name| languages.language(&name))
            .map(|language| language.highlights)
    };
    let names = |query: &str| -> BTreeSet<String> {
        let words =
            query.split(|letter: char| !(letter.is_alphanumeric() || "@._".contains(letter)));
        words
            .filter_map(|word| Some(word.strip_prefix('@')?.to_string()))
            .collect()
    };
    let of_markdown: BTreeSet<_> = queries(true).flat_map(|query| names(&query)).collect();
    let of_others: BTreeSet<_> = queries(false).flat_map(|query| names(&query)).collect();
    let shared: Vec<_> = of_markdown.intersection(&of_others).collect();
    assert_eq!(shared, ["string.escape"]);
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
