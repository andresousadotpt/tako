use gpui::{App, Div, InteractiveElement, ParentElement, Styled, div, px};

use crate::theme::palette::Color;
use crate::theme::{TakoTheme, hsla};

const BAR_HEIGHT: f32 = 8.;
const GAP: f32 = 8.;
const LINE_HEIGHT: f32 = 20.;
const INDENT: f32 = 16.;
const NUMBER_WIDTH: f32 = 14.;
const DOT: f32 = 10.;

#[derive(Debug, Clone, Copy)]
enum Kind {
    Same,
    Added,
    Removed,
}

type CodeLine = (Kind, f32, &'static [f32]);

const CODE: [CodeLine; 12] = [
    (Kind::Same, 0., &[40., 90., 60.]),
    (Kind::Same, 0., &[]),
    (Kind::Same, 0., &[52., 38., 120., 70.]),
    (Kind::Removed, 1., &[44., 30., 86.]),
    (Kind::Added, 1., &[44., 30., 104.]),
    (Kind::Added, 2., &[96., 70.]),
    (Kind::Added, 2., &[60., 84.]),
    (Kind::Added, 1., &[24.]),
    (Kind::Same, 1., &[52., 64.]),
    (Kind::Same, 0., &[14.]),
    (Kind::Same, 0., &[]),
    (Kind::Added, 0., &[44., 102., 60., 90.]),
];
const STEPS: [&[f32]; 4] = [&[150., 60.], &[90., 130.], &[120., 70.], &[60., 110., 40.]];
const CARDS: [[&[f32]; 3]; 2] = [
    [&[70., 54.], &[330.], &[140.]],
    [&[70., 54.], &[270.], &[140.]],
];
const TEXT: [&[f32]; 2] = [&[180., 120., 90.], &[140., 60.]];

fn bar(width: f32, color: Color) -> Div {
    div()
        .flex_none()
        .w(px(width))
        .h(px(BAR_HEIGHT))
        .rounded(px(BAR_HEIGHT / 2.))
        .bg(hsla(color))
}

fn line(widths: &[f32], color: Color) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(GAP))
        .overflow_hidden()
        .children(widths.iter().map(|width| bar(*width, color)))
}

pub fn covered_code(cx: &App) -> Div {
    let palette = cx.palette();
    let code_line = |(kind, indent, widths): CodeLine| {
        let (bars, behind) = match kind {
            Kind::Same => (palette.border, None),
            Kind::Added => (palette.added_word, Some(palette.success_box)),
            Kind::Removed => (palette.removed_word, Some(palette.error_box)),
        };
        let row = div()
            .flex()
            .items_center()
            .h(px(LINE_HEIGHT))
            .px(px(14.))
            .child(bar(NUMBER_WIDTH, palette.border))
            .child(line(widths, bars).ml(px(24. + indent * INDENT)));
        match behind {
            Some(color) => row.bg(hsla(color)),
            None => row,
        }
    };
    div()
        .debug_selector(|| "covered-code".to_string())
        .flex()
        .flex_col()
        .py(px(4.))
        .children(CODE.map(code_line))
}

pub fn covered_steps(cx: &App) -> Div {
    let color = cx.palette().border;
    let step = |widths: &[f32]| {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(LINE_HEIGHT))
            .child(
                div()
                    .flex_none()
                    .size(px(DOT))
                    .rounded_full()
                    .bg(hsla(color)),
            )
            .child(line(widths, color))
    };
    div()
        .debug_selector(|| "covered-steps".to_string())
        .flex()
        .flex_col()
        .px(px(14.))
        .pt(px(6.))
        .pb(px(8.))
        .children(STEPS.map(step))
}

pub fn covered_cards(cx: &App) -> Div {
    let palette = cx.palette();
    let card = |widths: &[&[f32]]| {
        let lines = widths.iter().map(|widths| line(widths, palette.border));
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .p(px(14.))
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.raised))
            .children(lines)
    };
    div()
        .debug_selector(|| "covered-cards".to_string())
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(12.))
        .children(CARDS.map(|widths| card(&widths)))
}

pub fn covered_text(cx: &App) -> Div {
    let color = cx.palette().border;
    let text_line = |widths: &[f32]| line(widths, color).h(px(LINE_HEIGHT));
    div()
        .debug_selector(|| "covered-text".to_string())
        .flex()
        .flex_col()
        .children(TEXT.map(text_line))
}
