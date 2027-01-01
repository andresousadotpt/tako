use gpui::prelude::FluentBuilder;
use gpui::{App, Div, ParentElement, Styled, div, px};
use gpui_component::Icon;
use gpui_kit_assets::IconName;

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checked {
    Right,
    Wrong,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Look {
    pub is_picked: bool,
    pub is_muted: bool,
    pub checked: Option<Checked>,
}

pub fn numbered_choice(place: usize, text: String, look: Look, cx: &App) -> Div {
    let palette = cx.palette();
    let checked = look.checked.map(|checked| match checked {
        Checked::Right => (
            palette.success_border,
            palette.success_box,
            palette.success,
            IconName::Check,
        ),
        Checked::Wrong => (
            palette.error_border,
            palette.error_box,
            palette.error,
            IconName::X,
        ),
    });
    let color = match checked {
        Some((_, _, color, _)) => color,
        None if look.is_muted => palette.muted,
        None => palette.text,
    };
    let sign = checked.map(|(_, _, color, icon)| {
        Icon::new(icon)
            .size(px(13.))
            .flex_none()
            .text_color(hsla(color))
    });
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(36.))
        .mx(px(-8.))
        .px(px(7.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.ice))
        .when(look.is_picked, |row| {
            row.border_color(hsla(palette.ice_strong))
                .bg(hsla(palette.background))
        })
        .when_some(checked, |row, (border, fill, _, _)| {
            row.border_color(hsla(border)).bg(hsla(fill))
        })
        .child(number_key(place, look.is_picked, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(color))
                .child(text),
        )
        .children(sign)
}

pub fn number_key(place: usize, is_picked: bool, cx: &App) -> Div {
    let palette = cx.palette();
    let (fill, edge, color) = if is_picked {
        (palette.tako_blue, palette.tako_blue, palette.on_tako_blue)
    } else {
        (palette.background, palette.border_strong, palette.text_soft)
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded(px(5.))
        .border_1()
        .border_color(hsla(edge))
        .bg(hsla(fill))
        .text_role(TextRole::Small, cx)
        .text_color(hsla(color))
        .child((place + 1).to_string())
}
