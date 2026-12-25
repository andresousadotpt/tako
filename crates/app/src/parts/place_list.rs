use std::iter;
use std::ops::Range;

use gpui::{
    AnyElement, App, Div, HighlightStyle, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, Stateful, Styled, StyledText, div, px, relative,
};
use gpui_component::Icon;
use gpui_component::scroll::ScrollbarHandle;
use gpui_kit_assets::IconName;

use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::parts::scroll_bar::scroll_bar;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const PLACE_ROW: f32 = 24.;
const FILE_ROW: f32 = 32.;
const ABOVE_THE_FIRST_FILE: f32 = 5.;
const TALLEST: f32 = 240.;
const PART_OF_THE_EDITOR: f32 = 0.32;
const HEAD: f32 = 36.;
const MARGIN: f32 = 14.;
pub const LINE_NUMBER_ENDS_AT: f32 = 66.;
pub const CODE_STARTS_AT: f32 = 82.;
const BESIDE_THE_PICKED_ROW: f32 = 6.;
const NAME_BOX: f32 = 16.;
const SCROLL_BAR_WIDTH: Pixels = px(5.);
const HOW_TO_MOVE: &str = "↑↓ move";
const HOW_TO_OPEN_A_LEVEL: &str = "→ open level";
const HOW_TO_OPEN: &str = "↵ open";

#[derive(Default)]
pub struct Head {
    pub title: &'static str,
    pub name: Option<SharedString>,
    pub switch: Option<[Stateful<Div>; 2]>,
    pub count: Option<SharedString>,
}

pub struct PlaceLine {
    pub number: SharedString,
    pub text: SharedString,
    pub lit: Vec<Range<usize>>,
    pub colors: Vec<(Range<usize>, HighlightStyle)>,
    pub is_picked: bool,
}

pub struct Message {
    pub title: SharedString,
    pub detail: SharedString,
    pub buttons: Vec<Stateful<Div>>,
    pub error: Option<SharedString>,
}

pub fn place_list(head: Div, body: AnyElement, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .h(relative(PART_OF_THE_EDITOR))
        .max_h(px(TALLEST))
        .border_y_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(head)
        .child(div().flex_1().min_h_0().child(body))
}

pub fn head(head: Head, close: Stateful<Div>, cx: &App) -> Div {
    let palette = cx.palette();
    let has_rows = head.count.is_some();
    let open_level = head.switch.is_some().then_some(HOW_TO_OPEN_A_LEVEL);
    let keys = iter::once(HOW_TO_MOVE)
        .chain(open_level)
        .chain([HOW_TO_OPEN]);
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap_4()
        .h(px(HEAD))
        .pl(px(MARGIN))
        .pr(px(10.))
        .border_b_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_color(hsla(palette.muted))
        .child(
            div()
                .flex()
                .items_center()
                .min_w_0()
                .child(
                    div()
                        .flex_none()
                        .text_role(TextRole::Button, cx)
                        .text_color(hsla(palette.text))
                        .child(head.title),
                )
                .children(head.name.map(|name| {
                    div()
                        .min_w_0()
                        .truncate()
                        .ml(px(5.))
                        .text_role(TextRole::Mono, cx)
                        .text_color(hsla(palette.text))
                        .child(name)
                }))
                .children(head.switch.map(|sides| {
                    div()
                        .flex()
                        .flex_none()
                        .gap(px(2.))
                        .ml(px(16.))
                        .children(sides)
                }))
                .children(head.count.map(|count| {
                    div()
                        .flex_none()
                        .ml(px(10.))
                        .text_role(TextRole::Detail, cx)
                        .child(count)
                })),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(13.))
                .text_role(TextRole::Small, cx)
                .children(keys.filter(|_| has_rows).map(|keys| div().child(keys)))
                .child(close),
        )
}

pub fn close_button(id: &'static str, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let (fill, hover) = (hsla(palette.nav_highlight), hsla(palette.text));
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .justify_center()
        .ml(px(-7.))
        .size(px(20.))
        .rounded(px(4.))
        .cursor_pointer()
        .hover(move |style| style.bg(fill).text_color(hover))
        .child(Icon::new(IconName::X).size(px(14.)))
}

pub fn file_row_height(is_first: bool) -> f32 {
    if is_first {
        FILE_ROW + ABOVE_THE_FIRST_FILE
    } else {
        FILE_ROW
    }
}

pub fn file_row(
    badge: Option<&str>,
    path: SharedString,
    places: usize,
    is_first: bool,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let above = file_row_height(is_first) - FILE_ROW;
    div()
        .flex()
        .items_center()
        .gap_2()
        .w_full()
        .h(px(file_row_height(is_first)))
        .pt(px(above))
        .pl(px(MARGIN))
        .pr(px(16.))
        .children(badge.and_then(|badge| badge_unless_scratch(badge, BadgeSize::Medium, cx)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_ellipsis_start()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text_soft))
                .child(path),
        )
        .child(
            div()
                .flex_none()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(palette.label))
                .child(places.to_string()),
        )
}

pub fn place_row(line: PlaceLine, cx: &App) -> Div {
    row_box(line.number.clone(), line.is_picked, cx, |row| {
        fill_with_code(row, &line, cx)
    })
}

pub fn fill_with_code(row: Div, line: &PlaceLine, cx: &App) -> Div {
    let palette = cx.palette();
    let part = |range: Range<usize>| {
        let colors = line.colors.iter().filter_map(|(colored, style)| {
            let (start, end) = (colored.start.max(range.start), colored.end.min(range.end));
            (start < end).then(|| (start - range.start..end - range.start, *style))
        });
        let text = line.text.get(range.clone()).unwrap_or_default();
        StyledText::new(text.to_string()).with_highlights(colors.collect::<Vec<_>>())
    };
    let mut done = 0;
    let mut parts = Vec::new();
    for lit in line.lit.iter().filter(|lit| !lit.is_empty()) {
        parts.push(div().flex_none().child(part(done..lit.start)));
        parts.push(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(NAME_BOX))
                .mx(px(-1.))
                .px(px(1.))
                .rounded(px(3.))
                .bg(hsla(palette.ice_strong))
                .child(part(lit.clone())),
        );
        done = lit.end;
    }
    row.child(
        div()
            .flex_none()
            .w(px(CODE_STARTS_AT - LINE_NUMBER_ENDS_AT)),
    )
    .children(parts)
    .child(
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .child(part(done..line.text.len())),
    )
}

pub fn row_box(
    number: SharedString,
    is_picked: bool,
    cx: &App,
    fill: impl FnOnce(Div) -> Div,
) -> Div {
    let palette = cx.palette();
    let hover = hsla(palette.nav_highlight);
    let number_width = LINE_NUMBER_ENDS_AT - BESIDE_THE_PICKED_ROW;
    let row = fill(numbered_row(number, number_width, is_picked, cx));
    let row = if is_picked {
        row.bg(hsla(palette.fill))
    } else {
        row.hover(move |style| style.bg(hover))
    };
    div()
        .w_full()
        .h(px(PLACE_ROW))
        .px(px(BESIDE_THE_PICKED_ROW))
        .cursor_pointer()
        .child(row)
}

pub fn numbered_row(number: SharedString, number_width: f32, is_picked: bool, cx: &App) -> Div {
    let palette = cx.palette();
    let number_color = if is_picked {
        palette.label
    } else {
        palette.muted
    };
    div()
        .flex()
        .items_center()
        .size_full()
        .rounded(px(6.))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_role(TextRole::Mono, cx)
        .text_color(hsla(palette.text))
        .child(
            div()
                .flex_none()
                .w(px(number_width))
                .text_right()
                .text_color(hsla(number_color))
                .child(number),
        )
}

pub fn scrolling_rows(
    rows: impl IntoElement,
    scroll: &(impl ScrollbarHandle + Clone),
    cx: &App,
) -> Div {
    div().relative().size_full().child(rows).child(scroll_bar(
        "place-list-scroll-bar",
        scroll,
        SCROLL_BAR_WIDTH,
        cx,
    ))
}

pub fn waiting(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px_6()
        .pt(px(21.))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text.into())
}

pub fn message(message: Message, cx: &App) -> Div {
    let palette = cx.palette();
    let buttons = message.buttons;
    div()
        .flex()
        .flex_col()
        .px_6()
        .pt(px(20.))
        .child(
            div()
                .debug_selector(|| "places-message".to_string())
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(message.title),
        )
        .child(
            div()
                .mt(px(8.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(message.detail),
        )
        .children((!buttons.is_empty()).then(|| div().flex().gap_2().mt(px(13.)).children(buttons)))
        .children(message.error.map(|error| {
            div()
                .mt(px(9.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.error))
                .child(error)
        }))
}
