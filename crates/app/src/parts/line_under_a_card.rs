use gpui::{App, Div, ParentElement, SharedString, Styled, div, px};

use crate::theme::hsla;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};

pub fn line_under_a_card(text: impl Into<SharedString>, color: Color, cx: &App) -> Div {
    div()
        .px(px(15.))
        .pt_2()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(color))
        .child(text.into())
}
