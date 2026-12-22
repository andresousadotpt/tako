use gpui::{AnyElement, App, Div, ParentElement, SharedString, Styled, div, px};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn empty_tab(
    title: &'static str,
    text: impl Into<SharedString>,
    buttons: Vec<AnyElement>,
    cx: &App,
) -> Div {
    let buttons = (!buttons.is_empty()).then(|| button_row(buttons));
    tab_text()
        .children(title_and_text(title, text, cx))
        .children(buttons)
}

pub fn tab_text() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_start()
        .px(px(24.))
        .pt(px(56.))
}

pub fn title_and_text(title: &'static str, text: impl Into<SharedString>, cx: &App) -> [Div; 2] {
    let palette = cx.palette();
    [
        div()
            .text_role(TextRole::Label, cx)
            .text_size(px(16.))
            .line_height(px(19.))
            .text_color(hsla(palette.text))
            .child(title),
        div()
            .pt(px(9.))
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.muted))
            .child(text.into()),
    ]
}

pub fn button_row(buttons: Vec<AnyElement>) -> Div {
    div().flex().gap_2().pt(px(26.)).children(buttons)
}
