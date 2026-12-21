use gpui::{
    App, BoxShadow, Div, Hsla, IntoElement, ParentElement, SharedString, Styled, div, point, px,
    relative,
};

use crate::parts::context_ring::NEAR_LIMIT;
use crate::theme::palette::Color;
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
    card_frame(cx)
        .child(card_heading(
            card.arm,
            small_note(card.model, palette.muted, cx),
            cx,
        ))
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
        .child(small_note(card.note, note, cx))
}

pub fn card_frame(cx: &App) -> Div {
    let palette = cx.palette();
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
        .shadow(vec![BoxShadow {
            color: Hsla::black().opacity(palette.shadow_alpha),
            offset: point(px(0.), px(8.)),
            blur_radius: px(24.),
            spread_radius: px(0.),
            inset: false,
        }])
}

pub fn card_heading(arm: impl Into<SharedString>, model: impl IntoElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(cx.palette().text))
                .child(arm.into()),
        )
        .child(model)
}

pub fn small_note(text: impl Into<SharedString>, color: Color, cx: &App) -> Div {
    div()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(color))
        .child(text.into())
}
