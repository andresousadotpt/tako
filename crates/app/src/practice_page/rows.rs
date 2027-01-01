use gpui::{
    App, Div, FontFeatures, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div,
    px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::practice::{
    Asks, Format, PracticeAnswerResult, PracticeItem, RightAnswer, Verdict,
};
use tako_terminal::{visible, visible_lines};

use crate::labels::practice::{ONE_GAP, YOUR_WAY_WORKS, the_code_says};
use crate::parts::button::NamedButton;
use crate::parts::numbered_choice::{Checked, Look, numbered_choice};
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

pub fn shown_on_ice(item: &PracticeItem, cx: &App) -> impl Iterator<Item = Div> {
    let palette = cx.palette();
    let framed = |block: Div| {
        block
            .mt(px(8.))
            .border_1()
            .border_color(hsla(palette.ice_strong))
            .bg(hsla(palette.background))
    };
    let is_a_gap = matches!(item.asks, Asks::Gap { .. });
    let code = item.code.as_deref().filter(|_| !is_a_gap).map(|code| {
        let code = if item.format == Format::BreakIt {
            diff_box(code, cx)
        } else {
            code_box(&visible_lines(code), cx)
        };
        framed(code).debug_selector(|| "flash-code".to_string())
    });
    let error = item.error.as_deref();
    let error = error.map(|error| framed(error_box(error, cx)));
    code.into_iter().chain(error)
}

pub fn checked_choices(
    choices: &[String],
    yours: Option<usize>,
    result: &PracticeAnswerResult,
    cx: &App,
) -> impl Iterator<Item = Div> {
    let is_right = result.verdict == Verdict::Right;
    let right = match result.right {
        Some(RightAnswer::Choice { choice }) => Some(choice),
        _ => None,
    };
    choices.iter().enumerate().map(move |(place, text)| {
        let checked = match (yours == Some(place), is_right) {
            (true, true) => Some(Checked::Right),
            (true, false) => Some(Checked::Wrong),
            (false, _) => (right == Some(place)).then_some(Checked::Right),
        };
        let look = Look {
            checked,
            ..Look::default()
        };
        numbered_choice(place, visible(text), look, cx)
    })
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
        .button_named(text)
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
                .ml(px(8.))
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

pub fn wrong_box(title: &'static str, gap: Option<&str>, cx: &App) -> Div {
    let palette = cx.palette();
    let colors = [palette.error_border, palette.error_box, palette.error];
    box_with_a_gap(title, gap, colors, cx).debug_selector(|| "practice-wrong".to_string())
}

pub fn your_way_box(says: &str, cx: &App) -> Div {
    let palette = cx.palette();
    let colors = [palette.success_border, palette.success_box, palette.success];
    box_with_a_gap(YOUR_WAY_WORKS, Some(&the_code_says(says)), colors, cx)
        .debug_selector(|| "practice-right".to_string())
}

pub fn one_gap_box(gap: &str, cx: &App) -> Div {
    let palette = cx.palette();
    let colors = [palette.soon_badge, palette.soon_box, palette.soon];
    box_with_a_gap(ONE_GAP, Some(gap), colors, cx).debug_selector(|| "practice-close".to_string())
}

fn box_with_a_gap(
    title: &'static str,
    gap: Option<&str>,
    [border, fill, color]: [Color; 3],
    cx: &App,
) -> Div {
    let gap = gap.map(|gap| {
        div()
            .text_role(TextRole::Body, cx)
            .text_color(hsla(cx.palette().text))
            .child(visible(gap))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .px(px(10.))
        .py(px(8.))
        .rounded(px(7.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(fill))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(color))
                .child(title),
        )
        .children(gap)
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

pub fn failed_test_box(output: &str, cx: &App) -> Div {
    error_box(output, cx).bg(hsla(cx.palette().error_box))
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
