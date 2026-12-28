use gpui::{App, Div, Entity, FontWeight, ParentElement, Styled, div, px};
use gpui_component::input::{Input, InputState};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const CORNERS: f32 = 13.;

pub fn question_card(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .px(px(16.))
        .pt(px(12.))
        .pb(px(12.))
        .rounded_t(px(CORNERS))
        .border_b_1()
        .border_color(hsla(palette.ice_strong))
        .bg(hsla(palette.ice))
}

pub fn question_title(text: &'static str, cx: &App) -> Div {
    div()
        .text_role(TextRole::Small, cx)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(text)
}

pub fn question_field(input: &Entity<InputState>, height: f32, is_focused: bool, cx: &App) -> Div {
    let palette = cx.palette();
    let border = if is_focused {
        palette.active
    } else {
        palette.border_strong
    };
    div()
        .flex()
        .items_center()
        .h(px(height))
        .px(px(11.))
        .rounded(px(7.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(palette.background))
        .child(
            Input::new(input)
                .appearance(false)
                .p_0()
                .text_role(TextRole::Body, cx),
        )
}

pub fn question_trouble(text: String, cx: &App) -> Div {
    div()
        .mt(px(6.))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().error))
        .child(text)
}
