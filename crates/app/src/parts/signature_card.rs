use std::ops::Range;

use gpui::{App, Div, HighlightStyle, ParentElement, SharedString, Styled, StyledText, div, px};

use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 12.;
const LINE: f32 = 18.;

pub type Styles = Vec<(Range<usize>, HighlightStyle)>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Piece {
    pub text: SharedString,
    pub styles: Styles,
    pub is_lit: bool,
}

pub fn signature_card(lines: Vec<Vec<Piece>>, docs: Option<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    raised(6., cx)
        .flex_col()
        .gap(px(3.))
        .max_w_full()
        .px(px(PADDING))
        .py(px(6.))
        .child(
            div()
                .flex()
                .flex_col()
                .text_role(TextRole::Mono, cx)
                .line_height(px(LINE))
                .text_color(hsla(palette.text))
                .whitespace_nowrap()
                .children(lines.into_iter().map(|line| line_of(line, cx))),
        )
        .children(docs.map(|docs| {
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(docs)
        }))
}

fn line_of(pieces: Vec<Piece>, cx: &App) -> Div {
    let lit = hsla(cx.palette().ice_strong);
    div().flex().children(pieces.into_iter().map(|piece| {
        let text = StyledText::new(piece.text).with_highlights(piece.styles);
        let shown = div().flex_none().child(text);
        if piece.is_lit {
            shown.rounded(px(3.)).bg(lit)
        } else {
            shown
        }
    }))
}
