use gpui::{
    App, Div, FontFeatures, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div,
    px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_terminal::{visible, visible_lines};

use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const CODE_LINE: f32 = 17.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceLook {
    Open,
    Right,
    Wrong,
}

pub fn choice_row(text: String, look: ChoiceLook, cx: &App) -> Div {
    let palette = cx.palette();
    let (border, fill, color, icon) = match look {
        ChoiceLook::Open => (
            palette.border_strong,
            palette.background,
            palette.text,
            None,
        ),
        ChoiceLook::Right => (
            palette.success_border,
            palette.success_box,
            palette.success,
            Some(IconName::Check),
        ),
        ChoiceLook::Wrong => (
            palette.error_border,
            palette.error_box,
            palette.error,
            Some(IconName::X),
        ),
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(31.))
        .px(px(10.))
        .py(px(5.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(fill))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(color))
        .children(icon.map(|name| sign(name, color)))
        .child(div().min_w_0().child(text))
}

fn sign(name: IconName, color: Color) -> Icon {
    Icon::new(name).size(px(13.)).text_color(hsla(color))
}

pub fn rating_row(
    place: usize,
    text: &'static str,
    day: Option<String>,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    div()
        .id(("practice-rating", place))
        .debug_selector(move || format!("practice-rating-{}", place + 1))
        .flex()
        .items_center()
        .h(px(26.))
        .px(px(9.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .cursor_pointer()
        .hover(move |row| row.bg(hover))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text))
        .child(
            div()
                .w(px(18.))
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child((place + 1).to_string()),
        )
        .child(div().flex_1().child(text))
        .children(day.map(|day| {
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(day)
        }))
}

pub fn right_box(text: impl Into<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    verdict_box(palette.success_border, palette.success_box, cx)
        .debug_selector(|| "practice-right".to_string())
        .text_color(hsla(palette.success))
        .child(sign(IconName::Check, palette.success))
        .child(text.into())
}

pub fn wrong_box(text: impl Into<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    verdict_box(palette.error_border, palette.error_box, cx)
        .debug_selector(|| "practice-wrong".to_string())
        .text_color(hsla(palette.error))
        .child(sign(IconName::X, palette.error))
        .child(text.into())
}

fn verdict_box(border: Color, fill: Color, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(34.))
        .px(px(10.))
        .rounded(px(7.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(fill))
        .text_role(TextRole::Label, cx)
}

pub fn small_gray(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text.into())
}

pub fn text_under(text: &str, cx: &App) -> Div {
    div()
        .debug_selector(|| "practice-answer".to_string())
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().text))
        .child(visible_lines(text))
}

pub fn code_box(text: &str, cx: &App) -> Div {
    let palette = cx.palette();
    let lines = text.lines().map(|line| div().child(line.to_string()));
    div()
        .flex()
        .flex_col()
        .px(px(10.))
        .py(px(8.))
        .rounded(px(6.))
        .bg(hsla(palette.fill))
        .text_role(TextRole::MonoSmall, cx)
        .line_height(px(CODE_LINE))
        .font_features(FontFeatures::disable_ligatures())
        .text_color(hsla(palette.text))
        .children(lines)
}

pub fn error_box(text: &str, cx: &App) -> Div {
    code_box(&visible_lines(text), cx)
        .debug_selector(|| "practice-error".to_string())
        .text_color(hsla(cx.palette().error))
}

pub fn diff_box(diff: &str, cx: &App) -> Div {
    let palette = cx.palette();
    let lines = diff.lines().map(|line| {
        let color = match line.chars().next() {
            Some('+') => palette.success,
            Some('-') => palette.error,
            _ => palette.text,
        };
        div().text_color(hsla(color)).child(visible(line))
    });
    code_box("", cx)
        .debug_selector(|| "practice-diff".to_string())
        .children(lines)
}
