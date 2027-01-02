use gpui::prelude::FluentBuilder;
use gpui::{App, Div, InteractiveElement, ParentElement, Stateful, Styled, div, px};

use crate::parts::button::text_button;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 26.;

pub fn segments(each: impl IntoIterator<Item = Stateful<Div>>, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .p(px(3.))
        .rounded(px(8.))
        .bg(hsla(cx.palette().border))
        .children(each)
}

pub fn segment(id: &'static str, label: &'static str, is_picked: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let (role, color) = if is_picked {
        (TextRole::Button, palette.text)
    } else {
        (TextRole::Detail, palette.muted)
    };
    text_button(div().id(id), label, cx)
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .h(px(HEIGHT))
        .px(px(9.))
        .rounded(px(6.))
        .text_role(role, cx)
        .text_color(hsla(color))
        .when(is_picked, |segment| {
            segment.bg(hsla(palette.background)).shadow_sm()
        })
        .child(label)
}
