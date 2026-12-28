use gpui::{App, Div, ParentElement, SharedString, Styled, div, px};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    Filled,
    Outline,
    Quiet,
}

pub fn tag(text: impl Into<SharedString>, kind: TagKind, cx: &App) -> Div {
    let palette = cx.palette();
    let shape = div()
        .flex()
        .flex_none()
        .px_2()
        .py(px(3.))
        .rounded_full()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(palette.tako_blue_text))
        .child(text.into());
    match kind {
        TagKind::Filled => shape.bg(hsla(palette.ice_strong)),
        TagKind::Outline => shape
            .bg(hsla(palette.background))
            .border_1()
            .border_color(hsla(palette.tako_blue)),
        TagKind::Quiet => shape
            .bg(hsla(palette.border))
            .text_color(hsla(palette.text_soft)),
    }
}
