use gpui::{App, Div, ParentElement, Styled, div, px};
use gpui_component::Icon;
use gpui_kit_assets::IconName;

use crate::theme::{TakoTheme, hsla};

const HEAD: f32 = 12.;
const HEAD_TIP: f32 = 7.5;
const THICKNESS: f32 = 1.3;

pub fn arrow(length: f32, cx: &App) -> Div {
    let color = hsla(cx.palette().muted);
    div()
        .flex()
        .flex_none()
        .items_center()
        .w(px(length))
        .h(px(HEAD))
        .child(div().flex_1().h(px(THICKNESS)).bg(color))
        .child(
            Icon::new(IconName::ChevronRight)
                .size(px(HEAD))
                .flex_none()
                .ml(px(-HEAD_TIP))
                .mr(px(HEAD_TIP - HEAD))
                .text_color(color),
        )
}

pub fn edge_of_your_mac(cx: &App) -> Div {
    div()
        .absolute()
        .border_l_1()
        .border_dashed()
        .border_color(hsla(cx.palette().border_strong))
}
