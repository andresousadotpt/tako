use gpui_component::ThemeMode;
use gpui_component::highlighter::HighlightThemeStyle;
use serde::Deserialize;

const TAKO: &str = include_str!("tako.json");

#[derive(Deserialize)]
struct ThemeFile {
    themes: Vec<SyntaxTheme>,
}

#[derive(Deserialize)]
struct SyntaxTheme {
    appearance: ThemeMode,
    style: HighlightThemeStyle,
}

pub fn style(mode: ThemeMode) -> Option<HighlightThemeStyle> {
    let file: ThemeFile = serde_json::from_str(TAKO).ok()?;
    file.themes
        .into_iter()
        .find(|theme| theme.appearance == mode)
        .map(|theme| theme.style)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use gpui::Hsla;
    use gpui_component::Rope;
    use gpui_component::highlighter::{HighlightTheme, SyntaxHighlighter};
    use serde_json::Value;

    use super::*;
    use crate::theme::contrast::{AA_TEXT, ratio};
    use crate::theme::hsla;
    use crate::theme::palette::{Color, DARK, LIGHT, Palette};

    const MODES: [(ThemeMode, &Palette); 2] =
        [(ThemeMode::Light, &LIGHT), (ThemeMode::Dark, &DARK)];
    const NAMES: [&str; 7] = [
        "comment", "function", "keyword", "number", "string", "tag", "type",
    ];

    fn colors(mode: ThemeMode) -> BTreeMap<String, Color> {
        let file: Value = serde_json::from_str(TAKO).unwrap();
        let theme = file["themes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|theme| theme["appearance"] == mode.name())
            .unwrap();
        theme["style"]["syntax"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, style)| {
                let hex = style["color"].as_str().unwrap().trim_start_matches('#');
                (name.clone(), Color(u32::from_str_radix(hex, 16).unwrap()))
            })
            .collect()
    }

    fn code_backgrounds(palette: &Palette) -> [(&'static str, Color); 9] {
        [
            ("background", palette.background),
            ("raised", palette.raised),
            ("subtle", palette.subtle),
            ("fill", palette.fill),
            ("ice", palette.ice),
            ("success_box", palette.success_box),
            ("error_box", palette.error_box),
            ("an added word", palette.added_word),
            ("a removed word", palette.removed_word),
        ]
    }

    #[test]
    fn the_view_gets_the_color_of_each_name() {
        for (mode, _) in MODES {
            let syntax = style(mode).unwrap().syntax;
            let colors = colors(mode);
            assert_eq!(colors.keys().collect::<Vec<_>>(), NAMES);
            for (name, color) in colors {
                let shown: Option<Hsla> = syntax.style(&name).and_then(|style| style.color);
                assert_eq!(shown, Some(hsla(color)), "{name}");
            }
        }
    }

    #[test]
    fn a_name_the_theme_leaves_out_keeps_the_text_color() {
        for (mode, _) in MODES {
            let syntax = style(mode).unwrap().syntax;
            assert_eq!(syntax.style("variable"), None);
            assert_eq!(syntax.style("constant"), None);
        }
    }

    #[test]
    fn every_color_passes_aa_on_every_background_code_sits_on() {
        for (mode, palette) in MODES {
            let code = colors(mode)
                .into_iter()
                .chain([("text".to_string(), palette.text)]);
            for (name, color) in code {
                for (on, background) in code_backgrounds(palette) {
                    let value = ratio(color, background);
                    assert!(
                        value >= AA_TEXT,
                        "{}: {name} on {on} is {value:.2}",
                        mode.name()
                    );
                }
            }
        }
    }

    #[test]
    fn a_tag_in_tsx_has_the_color_of_a_type() {
        let code = "const row = <div />\n";
        let start = code.find("div").unwrap();
        let mut highlighter = SyntaxHighlighter::new("tsx");
        highlighter.update(None, &Rope::from(code), None);
        for (mode, _) in MODES {
            let mut theme = (*HighlightTheme::default_light()).clone();
            theme.style = style(mode).unwrap();
            let styles = highlighter.styles(&(0..code.len()), &theme);
            let (_, tag) = styles
                .iter()
                .find(|(range, _)| *range == (start..start + 3))
                .unwrap();
            assert_eq!(tag.color, Some(hsla(colors(mode)["type"])));
        }
    }
}
