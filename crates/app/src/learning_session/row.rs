use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    div, px,
};

use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const CORNERS: f32 = 12.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Ice,
    Plain,
    Gray,
}

impl Ground {
    fn colors(self, cx: &App) -> (Color, Color) {
        let palette = cx.palette();
        match self {
            Ground::Ice => (palette.ice, palette.ice_strong),
            Ground::Plain => (palette.raised, palette.border),
            Ground::Gray => (palette.subtle, palette.border),
        }
    }
}

pub fn framed(ground: Ground, cx: &App) -> Div {
    let (fill, edge) = ground.colors(cx);
    div()
        .rounded(px(CORNERS))
        .border_1()
        .border_color(hsla(edge))
        .bg(hsla(fill))
}

pub fn row(ground: Ground, says: impl IntoElement, buttons: Vec<AnyElement>, cx: &App) -> Div {
    framed(ground, cx)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap_x(px(12.))
        .gap_y(px(8.))
        .min_h(px(46.))
        .pl(px(15.))
        .pr(px(13.))
        .py(px(8.))
        .child(div().flex_1().min_w(px(180.)).child(says))
        .child(div().flex().flex_none().gap(px(8.)).children(buttons))
}

pub fn with_buttons_below(
    ground: Ground,
    says: impl IntoElement,
    buttons: Vec<AnyElement>,
    cx: &App,
) -> Div {
    framed(ground, cx)
        .flex()
        .flex_col()
        .gap(px(8.))
        .px(px(15.))
        .child(says)
        .child(div().flex().flex_wrap().gap(px(8.)).children(buttons))
}

pub fn says(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().text))
        .child(text.into())
}

pub fn title(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Label, cx)
        .text_color(hsla(cx.palette().text))
        .child(text.into())
}

pub fn small(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text.into())
}

pub fn trouble(text: Option<&String>, cx: &App) -> Option<Div> {
    let text = text?.clone();
    Some(
        div()
            .debug_selector(|| "learning-trouble".to_string())
            .pt(px(6.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().error))
            .child(text),
    )
}
