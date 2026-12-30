use gpui::prelude::FluentBuilder;
use gpui::{
    App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Stateful, Styled, div, px,
};
use gpui_component::button::Button;

use crate::composer::chip;
use crate::parts::button::is_a_stop_for_tab;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const CHEVRON: &str = "⌄";
const HEIGHT: f32 = 28.;
const SIDE: f32 = 10.;

pub fn dropdown(id: impl Into<ElementId>, value: impl IntoElement, cx: &App) -> Stateful<Div> {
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
        .child(value)
        .child(div().text_color(hsla(palette.muted)).child(CHEVRON))
}

pub fn dropdown_that_filters(
    id: impl Into<ElementId>,
    value: impl IntoElement,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let active = hsla(palette.active);
    is_a_stop_for_tab(frame(id, cx))
        .border_color(hsla(palette.tako_blue))
        .bg(hsla(palette.tako_blue))
        .text_color(hsla(palette.on_tako_blue))
        .cursor_pointer()
        .focus_visible(move |style| style.border_color(active))
        .child(value)
        .child(CHEVRON)
}

pub fn dropdown_you_cant_open(
    id: impl Into<ElementId>,
    value: impl IntoElement,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    frame(id, cx)
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_color(hsla(palette.faint))
        .child(value)
        .child(CHEVRON)
}

pub fn dropdown_button(
    id: &'static str,
    value: impl IntoElement,
    width: Option<f32>,
    cx: &App,
) -> Button {
    let palette = cx.palette();
    let inside = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_1p5()
        .when_some(width, |inside, width| inside.w(px(width - 2. * SIDE - 2.)))
        .child(div().min_w_0().truncate().child(value))
        .child(div().text_color(hsla(palette.muted)).child(CHEVRON));
    chip(id, id, cx)
        .h(px(HEIGHT))
        .px(px(SIDE))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text_soft))
        .child(inside)
}

fn frame(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .h(px(HEIGHT))
        .px(px(SIDE))
        .rounded(px(6.))
        .border_1()
        .text_role(TextRole::Detail, cx)
}
