use gpui::{App, Div, ParentElement, SharedString, Styled, div, px};

use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn pull_request_chip(repo: &str, label: impl Into<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .h(px(30.))
        .px(px(9.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(repo_badge(repo, BadgeSize::Large, cx))
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text))
                .child(label.into()),
        )
}
