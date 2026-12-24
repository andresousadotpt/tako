use gpui::{
    App, Div, FontWeight, InteractiveElement, ParentElement, Pixels, SharedString, Styled, Window,
    div, px,
};

use crate::labels;
use crate::marked_lines::{MarkedLine, Piece};
use crate::parts::row_under::row_under;
use crate::text_width::letter_width;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIDE_PADDING: f32 = 8.;
const SIGN: f32 = 16.;
const DIGIT_PER_FONT_SIZE: f32 = 0.7;

pub fn code_column(widest_number: usize, window: &Window) -> Pixels {
    let digits = widest_number.max(1).ilog10() + 1;
    let digit = TextRole::Mono.style().size * DIGIT_PER_FONT_SIZE;
    let line_number = px(digit * digits as f32) + window.rem_size();
    px(SIDE_PADDING + SIGN) + line_number * 2.
}

pub fn marked_row(
    id: SharedString,
    marked: &MarkedLine,
    code_column: Pixels,
    width: Pixels,
    window: &Window,
    cx: &App,
) -> Div {
    let letter = letter_width(px(TextRole::Mono.style().size), cx);
    let room = (width - code_column - px(SIDE_PADDING)).max(px(0.));
    let columns = (room / letter).floor() as usize;
    let selector = id.to_string();
    let text = div()
        .debug_selector(move || selector)
        .flex()
        .whitespace_nowrap()
        .text_role(TextRole::Mono, cx)
        .children(marked.pieces_in(columns).into_iter().map(|p| piece(p, cx)));
    under_the_line(text, marked, code_column, width, window, cx)
}

pub fn more_marked_row(
    marked: &MarkedLine,
    code_column: Pixels,
    width: Pixels,
    window: &Window,
    cx: &App,
) -> Div {
    let text = div()
        .debug_selector(|| "more-marked-lines".to_string())
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::more_lines_have_hidden_characters(marked.more_below));
    under_the_line(text, marked, code_column, width, window, cx)
}

fn piece(piece: Piece, cx: &App) -> Div {
    let palette = cx.palette();
    let shown = div().flex_none();
    let shown = if piece.is_mark {
        shown
            .text_color(hsla(palette.soon))
            .font_weight(FontWeight::BOLD)
    } else {
        shown.text_color(hsla(palette.muted))
    };
    shown.child(piece.text)
}

fn under_the_line(
    text: Div,
    marked: &MarkedLine,
    code_column: Pixels,
    width: Pixels,
    window: &Window,
    cx: &App,
) -> Div {
    let content = div().overflow_hidden().pl(code_column).child(text);
    row_under(content, marked.kind, width, window, cx)
}
