use gpui::{App, Div, InteractiveElement, ParentElement, Pixels, Styled, div, px};

use crate::labels;
use crate::plan_card::trouble::Trouble;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const INNER_CORNERS: Pixels = px(9.);

pub fn card(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "plan-card".to_string())
        .flex()
        .flex_col()
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
}

pub fn head(note: String, end: Option<Div>, cx: &App) -> Div {
    let palette = cx.palette();
    band(cx)
        .rounded_t(INNER_CORNERS)
        .child(
            div()
                .flex_none()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(labels::task::PLAN),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(note),
        )
        .children(end.map(Div::flex_none))
}

pub fn count(text: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

pub fn needs_you(text: &'static str, cx: &App) -> Div {
    div()
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().soon))
        .child(text)
}

pub fn foot(cx: &App) -> Div {
    band(cx).rounded_b(INNER_CORNERS)
}

fn band(cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px(px(14.))
        .py(px(10.))
        .bg(hsla(cx.palette().subtle))
}

pub fn trouble_line(trouble: &Trouble, cx: &App) -> Div {
    let palette = cx.palette();
    let color = if trouble.needs_only_a_look {
        palette.soon
    } else {
        palette.error
    };
    div()
        .debug_selector(|| "plan-trouble".to_string())
        .px(px(15.))
        .pt_2()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(color))
        .child(trouble.text.clone())
}
