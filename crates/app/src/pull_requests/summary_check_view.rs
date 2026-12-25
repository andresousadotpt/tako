use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FontWeight, HighlightStyle, InteractiveElement,
    IntoElement, ParentElement, Pixels, StatefulInteractiveElement, Styled, UnderlineStyle, canvas,
    div, fill, point, px, size,
};
use gpui_component::input::{TextDecoration, TextareaState};
use gpui_component::{Icon, IconName};
use tako_protocol::pull_request::FindingKind;

use super::draw::{blue_text, gray_button, note, other_button};
use super::summary::SummaryView;
use super::summary_check::{CheckShown, FindingRow};
use crate::labels::push;
use crate::parts::working::working;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const MARK_WIDTH: f32 = 16.;
const LIGHTER: f32 = 0.6;
const SIDE: f32 = 13.;
const CORNER: f32 = 9.;

pub fn underlines(marked: &[Range<usize>], cx: &App) -> Vec<TextDecoration> {
    let style = HighlightStyle {
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            color: Some(hsla(cx.palette().text)),
            wavy: false,
        }),
        ..HighlightStyle::default()
    };
    let marks = marked.iter();
    marks
        .map(|range| TextDecoration::new(range.clone(), style))
        .collect()
}

pub fn filled_rows(text: Entity<TextareaState>, marked: Vec<Range<usize>>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |place, (), window, cx| {
            let color = hsla(cx.palette().soon_badge);
            let text = text.read(cx);
            let rows = marked
                .iter()
                .filter_map(|range| text.range_to_bounds(range));
            let rows: Vec<Bounds<Pixels>> = rows
                .map(|sentence| {
                    Bounds::new(
                        point(place.origin.x, sentence.origin.y),
                        size(place.size.width, sentence.size.height),
                    )
                })
                .map(|row| row.intersect(&place))
                .collect();
            for row in rows {
                window.paint_quad(fill(row, color));
            }
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .left(px(SIDE))
    .right(px(SIDE))
}

pub fn summary_check(shown: CheckShown, can_edit: bool, cx: &Context<SummaryView>) -> Div {
    let palette = cx.palette();
    let area = div()
        .debug_selector(|| "summary-check".to_string())
        .pt(px(14.))
        .flex()
        .flex_col()
        .gap(px(12.));
    match shown {
        CheckShown::NotYet => area.child(ask(push::CHECK, push::CHECK_IS_OPTIONAL, cx)),
        CheckShown::NotOffered { agent } => area.child(
            line()
                .child(gray_button("check-summary", push::CHECK, cx))
                .child(said(push::cant_check_with(&agent), palette.muted, cx)),
        ),
        CheckShown::Running => area.child(
            line()
                .gap_2()
                .child(working(cx))
                .child(said(push::CHECKING, palette.tako_blue_text, cx))
                .child(
                    other_button("stop-check", push::STOP, cx)
                        .on_click(cx.listener(|view, _, _, cx| view.stop_the_check(cx))),
                ),
        ),
        CheckShown::NoResult => area.child(
            line()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(note(push::CHECK_GAVE_NO_RESULT, palette.error, cx))
                        .child(note(push::YOU_CAN_STILL_OPEN_THE_PRS, palette.muted, cx)),
                )
                .child(check_button(push::TRY_AGAIN, cx)),
        ),
        CheckShown::FilesChanged => area.child(ask(
            push::CHECK_AGAIN,
            push::FILES_CHANGED_SINCE_THE_CHECK,
            cx,
        )),
        CheckShown::Result(result) => {
            let last = result.rows.len().saturating_sub(1);
            let rows: Vec<AnyElement> = result
                .rows
                .into_iter()
                .enumerate()
                .map(|(place, row)| {
                    finding(place, row, place == last, can_edit, cx).into_any_element()
                })
                .collect();
            let again = result
                .is_for_another_text
                .then(|| ask(push::CHECK_AGAIN, push::SUMMARY_CHANGED_SINCE_THE_CHECK, cx));
            area.children((!rows.is_empty()).then(|| findings(rows, cx)))
                .children(again)
        }
    }
}

fn line() -> Div {
    div().flex().items_center().gap(px(14.))
}

fn said(text: impl Into<gpui::SharedString>, color: Color, cx: &App) -> Div {
    note(text, color, cx).flex_1().min_w_0()
}

fn check_button(label: &'static str, cx: &Context<SummaryView>) -> impl IntoElement {
    other_button("check-summary", label, cx).on_click(cx.listener(|view, _, _, cx| view.check(cx)))
}

fn ask(label: &'static str, why: &'static str, cx: &Context<SummaryView>) -> Div {
    line()
        .child(check_button(label, cx))
        .child(said(why, cx.palette().muted, cx))
}

fn findings(rows: Vec<AnyElement>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .rounded(px(10.))
        .overflow_hidden()
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .children(rows)
}

fn finding(
    place: usize,
    row: FindingRow,
    is_last: bool,
    can_edit: bool,
    cx: &Context<SummaryView>,
) -> Div {
    let palette = cx.palette();
    let is_right = row.kind == FindingKind::Right;
    let title = div().child(row.title);
    let title = if is_right {
        title
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.muted))
    } else {
        title
            .text_role(TextRole::Label, cx)
            .text_color(hsla(palette.text))
    };
    let detail = (!row.detail.is_empty()).then(|| note(row.detail, palette.muted, cx));
    let take = row.summary_with_it.filter(|_| can_edit).map(|summary| {
        let label = match row.kind {
            FindingKind::Missing => push::ADD,
            FindingKind::Wrong | FindingKind::Right => push::FIX,
        };
        blue_text(format!("take-finding-{place}"), label, cx).on_click(
            cx.listener(move |view, _, window, cx| view.take(summary.clone(), window, cx)),
        )
    });
    let line = div()
        .debug_selector(move || format!("finding-{place}"))
        .flex()
        .items_start()
        .px(px(15.))
        .py(px(9.))
        .child(mark(row.kind, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(title)
                .children(detail),
        )
        .children(take.map(|take| take.pl_3()));
    let line = if place == 0 {
        line.rounded_t(px(CORNER))
    } else {
        line
    };
    let line = if is_last {
        line.rounded_b(px(CORNER))
    } else {
        line
    };
    if row.kind == FindingKind::Wrong {
        line.bg(hsla(palette.soon_badge.mix(palette.background, LIGHTER)))
    } else {
        line
    }
}

fn mark(kind: FindingKind, cx: &App) -> Div {
    let palette = cx.palette();
    let place = div()
        .flex_none()
        .w(px(MARK_WIDTH))
        .text_role(TextRole::Body, cx);
    match kind {
        FindingKind::Right => place.pt(px(4.)).child(
            Icon::new(IconName::Check)
                .size(px(12.))
                .text_color(hsla(palette.success)),
        ),
        FindingKind::Wrong | FindingKind::Missing => place
            .font_weight(FontWeight::BOLD)
            .text_color(hsla(palette.soon))
            .child("!"),
    }
}
