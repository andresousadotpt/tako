use gpui::{AnyElement, App, Div, ParentElement, SharedString, Styled, div, px};

use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub struct Notice {
    pub dot: Color,
    pub title: SharedString,
    pub lines: Vec<SharedString>,
}

pub fn notice(shown: Notice, buttons: Vec<AnyElement>, cx: &App) -> Div {
    notice_with_a_field(shown, buttons, None, cx)
}

pub fn notice_with_a_field(
    shown: Notice,
    buttons: Vec<AnyElement>,
    field: Option<AnyElement>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let lines = shown.lines.into_iter().map(|line| {
        div()
            .text_role(TextRole::Body, cx)
            .line_height(px(18.))
            .text_color(hsla(palette.muted))
            .child(line)
    });
    let title = div()
        .text_role(TextRole::Label, cx)
        .text_color(hsla(palette.text))
        .child(shown.title);
    let dot = div()
        .flex_none()
        .mt_1()
        .size_2()
        .rounded_full()
        .bg(hsla(shown.dot));
    let text = div()
        .flex()
        .flex_col()
        .min_w_0()
        .gap(px(2.))
        .child(title)
        .children(lines);
    let row = div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_start()
                .gap(px(9.))
                .child(dot)
                .child(text),
        )
        .child(div().flex().flex_none().gap_2().children(buttons));
    div()
        .flex()
        .flex_col()
        .gap_3()
        .px(px(14.))
        .py_3()
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
        .child(row)
        .children(field)
}
