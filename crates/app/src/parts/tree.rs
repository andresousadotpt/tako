use std::ops::Range;

use gpui::{
    App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    Styled, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;

use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TREE_ROW: f32 = 26.;
const TALLEST: f32 = 12. * TREE_ROW;
const WIDTH: f32 = 358.;
const AROUND_THE_ROWS: f32 = 4.;
const BESIDE_THE_ROWS: f32 = 5.;
const CHEVRON_STARTS_AT: f32 = 13.;
const NAME_STARTS_AT: f32 = 29.;
const EACH_LEVEL: f32 = 16.;
const CHEVRON: f32 = 10.;
const FIELD: f32 = 28.;
const LIT_BOX: f32 = 16.;

pub struct TreeRow {
    pub level: usize,
    pub name: SharedString,
    pub lit: Option<Range<usize>>,
    pub word: &'static str,
    pub is_picked: bool,
}

pub fn tree_box(cx: &App) -> Div {
    raised(10., cx)
        .flex_col()
        .w(px(WIDTH))
        .max_w_full()
        .overflow_hidden()
}

pub fn field_box(field: impl IntoElement, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex_none()
        .p(px(8.))
        .border_b_1()
        .border_color(hsla(palette.border))
        .child(
            div()
                .flex()
                .items_center()
                .h(px(FIELD))
                .px(px(8.))
                .rounded(px(6.))
                .border_1()
                .border_color(hsla(palette.border_strong))
                .child(field),
        )
}

pub fn does_scroll(count: usize) -> bool {
    count as f32 * TREE_ROW > TALLEST
}

pub fn rows_box(rows: impl IntoElement, count: usize) -> Div {
    div()
        .relative()
        .flex_none()
        .my(px(AROUND_THE_ROWS))
        .h(px((count as f32 * TREE_ROW).min(TALLEST)))
        .child(rows)
}

pub fn tree_row(row: TreeRow, chevron: Option<Stateful<Div>>, cx: &App) -> Div {
    let palette = cx.palette();
    let hover = hsla(palette.nav_highlight);
    let level = row.level as f32 * EACH_LEVEL;
    let lit = row.lit.clone().unwrap_or_default();
    let part = |range: Range<usize>| {
        let text = row.name.get(range).unwrap_or_default();
        SharedString::from(text.to_string())
    };
    let word = if row.is_picked {
        palette.label
    } else {
        palette.muted
    };
    let shown = div()
        .relative()
        .flex()
        .items_center()
        .size_full()
        .pl(px(NAME_STARTS_AT - BESIDE_THE_ROWS + level))
        .pr(px(10.))
        .rounded(px(6.))
        .children(chevron.map(|chevron| {
            chevron
                .absolute()
                .left(px(CHEVRON_STARTS_AT - BESIDE_THE_ROWS + level))
        }))
        .child(
            div()
                .flex()
                .flex_1()
                .items_center()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(part(0..lit.start))
                .children((!lit.is_empty()).then(|| {
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(LIT_BOX))
                        .mx(px(-1.))
                        .px(px(1.))
                        .rounded(px(3.))
                        .bg(hsla(palette.ice_strong))
                        .child(part(lit.clone()))
                }))
                .child(part(lit.end..row.name.len())),
        )
        .child(
            div()
                .flex_none()
                .ml(px(12.))
                .text_role(TextRole::Small, cx)
                .text_color(hsla(word))
                .child(row.word),
        );
    let shown = if row.is_picked {
        shown.bg(hsla(palette.fill))
    } else {
        shown.hover(move |style| style.bg(hover))
    };
    div()
        .w_full()
        .h(px(TREE_ROW))
        .px(px(BESIDE_THE_ROWS))
        .cursor_pointer()
        .child(shown)
}

pub fn chevron(id: ElementId, is_open: bool, cx: &App) -> Stateful<Div> {
    let icon = if is_open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(CHEVRON))
        .text_color(hsla(cx.palette().muted))
        .child(Icon::new(icon).size(px(CHEVRON)))
}

pub fn message(title: SharedString, detail: Option<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .px(px(15.))
        .py(px(12.))
        .child(
            div()
                .debug_selector(|| "tree-message".to_string())
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.text))
                .child(title),
        )
        .children(detail.map(|detail| {
            div()
                .debug_selector(|| "tree-message-detail".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(detail)
        }))
}

pub fn footer(text: SharedString, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "tree-footer".to_string())
        .flex()
        .flex_none()
        .items_center()
        .h(px(31.))
        .px(px(15.))
        .border_t_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::Small, cx)
        .text_color(hsla(palette.muted))
        .child(text)
}
