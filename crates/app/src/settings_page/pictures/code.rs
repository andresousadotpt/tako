use std::ops::Range;

use gpui::{App, Div, HighlightStyle, ParentElement, Styled, StyledText, div, px};
use gpui_component::ThemeMode;
use tako_protocol::syntax_themes::SyntaxTheme;

use crate::theme::hsla;
use crate::theme::palette::{DARK, LIGHT};
use crate::theme::syntax;
use crate::theme::type_scale::{TextRole, TextRoleExt};

pub const LINE: f32 = 18.;

pub type Piece = (&'static str, &'static str);

pub const PLAIN: &str = "";

const SAMPLE: [&[Piece]; 3] = [
    &[("comment", "// wait, then retry")],
    &[
        ("keyword", "await"),
        (PLAIN, " "),
        ("function", "sleep"),
        (PLAIN, "("),
        ("number", "200"),
        (PLAIN, ")"),
    ],
    &[
        ("function", "log"),
        (PLAIN, "("),
        ("string", "\"try\""),
        (PLAIN, ", "),
        ("variable", "tries"),
        (PLAIN, ")"),
    ],
];

pub fn theme_sample(mode: ThemeMode, name: &str, cx: &App) -> Div {
    let palette = match mode {
        ThemeMode::Light => &LIGHT,
        ThemeMode::Dark => &DARK,
    };
    let theme = syntax::chosen(cx).named(mode, name);
    let lines = SAMPLE.map(|pieces| code_line(pieces, theme, cx).h(px(LINE)));
    div()
        .px(px(11.))
        .pt(px(9.))
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text))
        .children(lines)
}

pub fn code_line(pieces: &[Piece], theme: Option<&SyntaxTheme>, cx: &App) -> Div {
    let mut text = String::new();
    let mut styles: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    for (name, piece) in pieces {
        let start = text.len();
        text.push_str(piece);
        if let Some(theme) = theme.filter(|_| *name != PLAIN) {
            styles.push((start..text.len(), syntax::style_of_name(theme, name)));
        }
    }
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_role(TextRole::MonoSmall, cx)
        .child(StyledText::new(text).with_highlights(styles))
}
