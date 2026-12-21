use gpui::{
    App, Div, ElementId, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div, px,
};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const CHEVRON: &str = "⌄";

pub fn dropdown(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .h(px(28.))
        .px(px(10.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text_soft))
        .text_role(TextRole::Detail, cx)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(value.into())
        .child(div().text_color(hsla(palette.muted)).child(CHEVRON))
}
