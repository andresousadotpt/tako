use gpui::prelude::FluentBuilder;
use gpui::{App, Div, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div, px};

use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::parts::tabs::tab;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const CALL_ROW: f32 = 28.;
const ABOVE_THE_ROWS: f32 = 5.;
const BESIDE_THE_ROWS: f32 = 5.;
const CHEVRON_STARTS_AT: f32 = 17.;
const NAME_STARTS_AT: f32 = 35.;
const EACH_LEVEL: f32 = 20.;
const PLACE_ENDS_AT: f32 = 14.;

pub struct CallRow {
    pub level: usize,
    pub name: SharedString,
    pub badge: Option<String>,
    pub place: SharedString,
    pub is_picked: bool,
}

pub struct Side {
    pub id: &'static str,
    pub name: &'static str,
    pub is_picked: bool,
}

pub fn switch(sides: [Side; 2], cx: &App) -> [Stateful<Div>; 2] {
    let picked = hsla(cx.palette().nav_highlight);
    sides.map(|side| {
        let shown = tab(side.id, side.name, None, side.is_picked, cx);
        shown.when(side.is_picked, |shown| shown.bg(picked))
    })
}

pub fn rows_box() -> Div {
    div().size_full().pt(px(ABOVE_THE_ROWS))
}

pub fn call_row(row: CallRow, chevron: Option<Stateful<Div>>, cx: &App) -> Div {
    let palette = cx.palette();
    let hover = hsla(palette.nav_highlight);
    let level = row.level as f32 * EACH_LEVEL;
    let place = if row.is_picked {
        palette.label
    } else {
        palette.muted
    };
    let shown = div()
        .relative()
        .flex()
        .items_center()
        .gap_4()
        .size_full()
        .pl(px(NAME_STARTS_AT - BESIDE_THE_ROWS + level))
        .pr(px(PLACE_ENDS_AT - BESIDE_THE_ROWS))
        .rounded(px(6.))
        .whitespace_nowrap()
        .children(chevron.map(|chevron| {
            chevron
                .absolute()
                .left(px(CHEVRON_STARTS_AT - BESIDE_THE_ROWS + level))
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(row.name),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .children(
                    row.badge
                        .and_then(|badge| badge_unless_scratch(&badge, BadgeSize::Medium, cx)),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_ellipsis_start()
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(place))
                        .child(row.place),
                ),
        );
    let shown = if row.is_picked {
        shown.bg(hsla(palette.fill))
    } else {
        shown.hover(move |style| style.bg(hover))
    };
    div()
        .w_full()
        .h(px(CALL_ROW))
        .px(px(BESIDE_THE_ROWS))
        .cursor_pointer()
        .child(shown)
}

pub fn note_row(level: usize, text: SharedString, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .w_full()
        .h(px(CALL_ROW))
        .pl(px(NAME_STARTS_AT + level as f32 * EACH_LEVEL))
        .pr(px(PLACE_ENDS_AT))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(text),
        )
}
