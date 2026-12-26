use gpui::{
    App, Div, ElementId, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div, px,
};

use crate::parts::button::is_a_stop_for_tab;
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
    let active = hsla(palette.active);
    is_a_stop_for_tab(frame(id, cx))
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text_soft))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .focus_visible(move |style| style.border_color(active))
        .child(value.into())
        .child(div().text_color(hsla(palette.muted)).child(CHEVRON))
}

pub fn dropdown_you_cant_open(
    id: impl Into<ElementId>,
    value: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    frame(id, cx)
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_color(hsla(palette.faint))
        .child(value.into())
        .child(CHEVRON)
}

fn frame(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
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
        .text_role(TextRole::Detail, cx)
}
