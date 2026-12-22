use gpui::{AnyElement, App, Div, ParentElement, Styled, div, px};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn empty_tab(
    title: &'static str,
    text: &'static str,
    buttons: Vec<AnyElement>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let buttons = (!buttons.is_empty()).then(|| div().flex().gap_2().pt(px(26.)).children(buttons));
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_start()
        .px(px(24.))
        .pt(px(56.))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_size(px(16.))
                .line_height(px(19.))
                .text_color(hsla(palette.text))
                .child(title),
        )
        .child(
            div()
                .pt(px(9.))
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(text),
        )
        .children(buttons)
}
