use gpui::{App, Div, ParentElement, SharedString, Styled, div, px, relative};

use crate::parts::context_ring::NEAR_LIMIT;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub struct ContextCard {
    pub arm: SharedString,
    pub model: SharedString,
    pub context: SharedString,
    pub used: f32,
    pub used_in_task: SharedString,
    pub note: SharedString,
}

pub fn context_card(card: ContextCard, cx: &App) -> Div {
    let palette = cx.palette();
    let used = card.used.clamp(0.0, 1.0);
    let near_limit = used >= NEAR_LIMIT;
    let (accent, track) = if near_limit {
        (palette.soon, palette.soon_badge)
    } else {
        (palette.tako_blue, palette.border)
    };
    let numbers = if near_limit {
        palette.soon
    } else {
        palette.text
    };
    let note = if near_limit {
        palette.soon
    } else {
        palette.muted
    };
    let row = |label: &'static str, value: SharedString, color| {
        div()
            .flex()
            .justify_between()
            .text_role(TextRole::Detail, cx)
            .child(div().text_color(hsla(palette.label)).child(label))
            .child(
                div()
                    .text_role(TextRole::Button, cx)
                    .text_color(hsla(color))
                    .child(value),
            )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .w(px(264.))
        .p(px(14.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_role(TextRole::Label, cx)
                        .text_color(hsla(palette.text))
                        .child(card.arm),
                )
                .child(
                    div()
                        .text_role(TextRole::Small, cx)
                        .text_color(hsla(palette.muted))
                        .child(card.model),
                ),
        )
        .child(row("Context", card.context, numbers))
        .child(
            div()
                .h(px(4.))
                .w_full()
                .rounded_full()
                .bg(hsla(track))
                .child(
                    div()
                        .h_full()
                        .w(relative(used))
                        .rounded_full()
                        .bg(hsla(accent)),
                ),
        )
        .child(row("Used in this task", card.used_in_task, palette.text))
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(note))
                .child(card.note),
        )
}
