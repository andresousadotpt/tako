use gpui::{
    App, BoxShadow, Div, Hsla, IntoElement, ParentElement, SharedString, Styled, div, point, px,
    relative,
};

use crate::parts::context_ring::{NEAR_LIMIT, ring_colors};
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub struct ContextCard {
    pub arm: SharedString,
    pub model: SharedString,
    pub usage: UsageRows,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsageRows {
    pub context: Option<(SharedString, f32)>,
    pub used_in_task: Option<SharedString>,
    pub note: Option<SharedString>,
}

pub fn context_card(card: ContextCard, cx: &App) -> Div {
    let model = small_note(card.model, cx.palette().muted, cx);
    card_frame(cx)
        .child(card_heading(card.arm, model, cx))
        .children(usage_rows(card.usage, cx))
}

pub fn usage_rows(usage: UsageRows, cx: &App) -> Vec<Div> {
    let palette = cx.palette();
    let near_limit = usage
        .context
        .as_ref()
        .is_some_and(|(_, used)| *used >= NEAR_LIMIT);
    let (numbers, note) = if near_limit {
        (palette.soon, palette.soon)
    } else {
        (palette.text, palette.muted)
    };
    let context = usage.context.map(|(count, used)| {
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(count_row("Context", count, numbers, cx))
            .child(context_bar(used, cx))
    });
    let used_in_task = usage
        .used_in_task
        .map(|tokens| count_row("Used in this task", tokens, palette.text, cx));
    let note = usage.note.map(|text| small_note(text, note, cx));
    context
        .into_iter()
        .chain(used_in_task)
        .chain(note)
        .collect()
}

fn count_row(label: &'static str, count: SharedString, color: Color, cx: &App) -> Div {
    div()
        .flex()
        .justify_between()
        .text_role(TextRole::Detail, cx)
        .child(div().text_color(hsla(cx.palette().label)).child(label))
        .child(
            div()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(color))
                .child(count),
        )
}

fn context_bar(used: f32, cx: &App) -> Div {
    let colors = ring_colors(used, cx.palette());
    div()
        .h(px(4.))
        .w_full()
        .rounded_full()
        .bg(colors.track)
        .child(
            div()
                .h_full()
                .w(relative(used.clamp(0.0, 1.0)))
                .rounded_full()
                .bg(colors.used),
        )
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
