use gpui::{
    AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement, Pixels, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};

use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: Pixels = px(300.);
const HEADING: Pixels = px(24.);
const ROW: Pixels = px(28.);
const AROUND: Pixels = px(6.);
const AROUND_THE_LIST: Pixels = px(14.);
const LINE: Pixels = px(9.);
const MOST_ROWS: usize = 9;
const RETURN: &str = "↵";

pub struct FixGroup {
    pub heading: &'static str,
    pub rows: Vec<AnyElement>,
}

pub fn height_of(groups: usize, rows: usize) -> Pixels {
    AROUND_THE_LIST + tallest_list(groups, rows)
}

fn tallest_list(groups: usize, rows: usize) -> Pixels {
    let lines = groups.saturating_sub(1) as f32;
    HEADING * groups as f32 + LINE * lines + ROW * rows.min(MOST_ROWS) as f32
}

pub fn fix_menu(
    groups: Vec<FixGroup>,
    scroll: &ScrollHandle,
    room: Pixels,
    cx: &App,
) -> Stateful<Div> {
    let rows = groups.iter().map(|group| group.rows.len()).sum();
    let tallest = tallest_list(groups.len(), rows);
    let tallest = (room - AROUND_THE_LIST).clamp(HEADING + ROW, tallest);
    raised(10., cx)
        .id("fix-menu")
        .flex_col()
        .w(WIDTH)
        .p(AROUND)
        .child(
            div()
                .id("fix-rows")
                .flex()
                .flex_col()
                .max_h(tallest)
                .overflow_y_scroll()
                .track_scroll(scroll)
                .children(groups.into_iter().enumerate().flat_map(|(index, group)| {
                    let line = (index > 0).then(|| line(cx).into_any_element());
                    let heading = heading(group.heading, cx).into_any_element();
                    line.into_iter().chain([heading]).chain(group.rows)
                })),
        )
}

fn heading(text: &'static str, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(HEADING)
        .px_2()
        .text_role(TextRole::Section, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

fn line(cx: &App) -> Div {
    let line = div().h(px(1.)).w_full().bg(hsla(cx.palette().border));
    div().flex().flex_none().items_center().h(LINE).child(line)
}

pub fn fix_row(index: usize, title: SharedString, is_picked: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.nav_highlight);
    let shown = div()
        .id(("fix", index))
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap_2()
        .h(ROW)
        .px_2()
        .rounded(px(6.))
        .cursor_pointer()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.text))
        .child(div().min_w_0().truncate().child(title));
    if is_picked {
        shown.bg(hsla(palette.fill)).child(
            div()
                .flex_none()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(RETURN),
        )
    } else {
        shown.hover(move |style| style.bg(hover))
    }
}
