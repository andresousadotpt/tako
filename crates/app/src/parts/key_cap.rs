use gpui::{App, Div, ParentElement, SharedString, Styled, div, px};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn key_cap(key: impl Into<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex_none()
        .px_1p5()
        .py_0p5()
        .rounded(px(4.))
        .border_1()
        .border_color(hsla(palette.border))
        .text_role(TextRole::Small, cx)
        .text_color(hsla(palette.muted))
        .child(key.into())
}

pub fn key_to_press(key: impl Into<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    key_cap(key, cx)
        .bg(hsla(palette.fill))
        .border_color(hsla(palette.border_strong))
        .text_color(hsla(palette.text_soft))
}
