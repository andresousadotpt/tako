use std::ops::Range;

use gpui::{
    App, Div, HighlightStyle, InteractiveElement, IntoElement, ParentElement, Pixels, SharedString,
    StatefulInteractiveElement, Styled, StyledText, div, px,
};

use gpui_component::text::{TextView, TextViewStyle};

use crate::markdown::{code_in_a_card, in_a_card};
use crate::parts::raised::raised;
use crate::text_width::letter_width;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const WIDTH: Pixels = px(320.);
pub const GAP: Pixels = px(4.);
pub const ROW: Pixels = px(26.);
pub const AROUND_THE_ROWS: Pixels = px(8.);
pub const LINE_OF_DOCS: Pixels = px(34.);
const BORDER: f32 = 1.;
const BESIDE_THE_ROWS: f32 = 3.;
const BESIDE_THE_NAME: f32 = 8.;
const BESIDE_THE_DOCS: f32 = 11.;
const ABOVE_THE_DOCS: f32 = 9.;
const FONT: Pixels = px(14.);
const LINE: Pixels = px(19.);

pub struct NameRow {
    pub name: SharedString,
    pub lit: Vec<Range<usize>>,
    pub detail: Option<SharedString>,
    pub is_picked: bool,
}

pub fn height_of(rows: usize) -> Pixels {
    ROW * rows as f32 + AROUND_THE_ROWS
}

pub fn completion_list(rows: impl IntoElement, shown: usize, width: Pixels, cx: &App) -> Div {
    raised(6., cx)
        .relative()
        .flex_none()
        .w(width)
        .h(height_of(shown))
        .p(px(BESIDE_THE_ROWS))
        .child(rows)
}

pub fn name_row(row: NameRow, cx: &App) -> Div {
    let palette = cx.palette();
    let hover = hsla(palette.nav_highlight);
    let lit = HighlightStyle::color(hsla(palette.tako_blue_text));
    let name = StyledText::new(row.name).with_highlights(row.lit.into_iter().map(|at| (at, lit)));
    let shown = div()
        .flex()
        .items_center()
        .gap(letter_width(FONT, cx))
        .w_full()
        .h(ROW)
        .px(px(BESIDE_THE_NAME))
        .rounded(px(4.))
        .cursor_pointer()
        .text_role(TextRole::Mono, cx)
        .text_size(FONT)
        .line_height(LINE)
        .text_color(hsla(palette.text))
        .child(div().flex_none().max_w_full().truncate().child(name))
        .children(row.detail.map(|detail| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .italic()
                .text_color(hsla(palette.muted))
                .child(detail)
        }));
    if row.is_picked {
        shown.bg(hsla(palette.fill))
    } else {
        shown.hover(move |style| style.bg(hover))
    }
}

pub fn docs_beside_the_list(
    code: Option<SharedString>,
    docs: Option<TextView>,
    width: Pixels,
    tallest: Pixels,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let around = px(2. * (ABOVE_THE_DOCS + BORDER));
    let text = div()
        .id("completion-docs-text")
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.))
        .max_h(tallest - around)
        .overflow_y_scroll()
        .children(code.map(|code| div().flex_none().child(code)))
        .children(docs.map(|docs| {
            let docs = in_a_card(docs, style_of_docs(cx)).text_color(hsla(palette.muted));
            div().flex_none().w_full().child(docs)
        }));
    docs_box(width, cx).py(px(ABOVE_THE_DOCS)).child(text)
}

fn style_of_docs(cx: &App) -> TextViewStyle {
    let code = code_in_a_card(FONT, cx)
        .line_height(LINE)
        .text_color(hsla(cx.palette().text));
    TextViewStyle::default()
        .heading_font_size(|_, _| FONT)
        .code_block(code)
}

pub fn line_of_docs(docs: SharedString, width: Pixels, cx: &App) -> Div {
    docs_box(width, cx)
        .items_center()
        .h(LINE_OF_DOCS)
        .child(div().min_w_0().truncate().child(docs))
}

fn docs_box(width: Pixels, cx: &App) -> Div {
    raised(6., cx)
        .flex_none()
        .w(width)
        .px(px(BESIDE_THE_DOCS))
        .text_role(TextRole::Mono, cx)
        .text_size(FONT)
        .line_height(LINE)
        .text_color(hsla(cx.palette().text))
}
