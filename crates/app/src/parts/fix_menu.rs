use gpui::{
    App, Div, InteractiveElement, IntoElement, ParentElement, Pixels, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};

use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: Pixels = px(300.);
const HEADING: Pixels = px(24.);
const ROW: Pixels = px(28.);
const AROUND: Pixels = px(6.);
const BORDER: Pixels = px(1.);
const MOST_ROWS: usize = 9;
const QUICK_FIXES: &str = "Quick fixes";
const RETURN: &str = "↵";

pub fn height_of(rows: usize) -> Pixels {
    around_the_rows() + ROW * rows.min(MOST_ROWS) as f32
}

fn around_the_rows() -> Pixels {
    HEADING + (AROUND + BORDER) * 2.
}

pub fn fix_menu(
    rows: impl Iterator<Item = impl IntoElement>,
    scroll: &ScrollHandle,
    room: Pixels,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let tallest = (room - around_the_rows()).clamp(ROW, ROW * MOST_ROWS as f32);
    raised(10., cx)
        .id("fix-menu")
        .flex_col()
        .w(WIDTH)
        .p(AROUND)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(HEADING)
                .px_2()
                .text_role(TextRole::Section, cx)
                .text_color(hsla(palette.muted))
                .child(QUICK_FIXES),
        )
        .child(
            div()
                .id("fix-rows")
                .flex()
                .flex_col()
                .max_h(tallest)
                .overflow_y_scroll()
                .track_scroll(scroll)
                .children(rows),
        )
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
