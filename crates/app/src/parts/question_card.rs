use gpui::{
    AnyElement, App, Div, Entity, FontWeight, ParentElement, SharedString, Styled, div, px,
};
use gpui_component::Icon;
use gpui_component::input::{Input, InputState};
use gpui_kit_assets::IconName;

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

pub fn question_card_on_its_own(cx: &App) -> Div {
    question_card(cx).rounded(px(CORNERS)).border_1()
}

pub fn question_title(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Small, cx)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(text.into())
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

pub struct Ended {
    pub is_right: bool,
    pub text: String,
    pub detail: Option<AnyElement>,
}

pub fn ended(ended: Ended, cx: &App) -> Div {
    let palette = cx.palette();
    let check = ended.is_right.then(|| {
        div().mt(px(3.)).flex_none().child(
            Icon::new(IconName::Check)
                .size(px(14.))
                .text_color(hsla(palette.success)),
        )
    });
    let detail = ended.detail.map(|detail| {
        div()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(detail)
    });
    let text = div()
        .text_role(TextRole::Label, cx)
        .text_color(hsla(palette.text))
        .child(ended.text);
    div()
        .flex()
        .gap(px(6.))
        .px(px(15.))
        .py(px(11.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .children(check)
        .child(div().flex_1().min_w_0().child(text).children(detail))
}
