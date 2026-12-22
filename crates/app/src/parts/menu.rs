use gpui::{App, Div, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div, px};

use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub struct MenuRow {
    pub id: &'static str,
    pub label: &'static str,
    pub keys: &'static str,
    pub is_on: bool,
}

pub fn menu_box(id: &'static str, width: f32, cx: &App) -> Stateful<Div> {
    raised(10., cx)
        .id(id)
        .debug_selector(move || id.to_string())
        .occlude()
        .flex_col()
        .w(px(width))
        .p(px(6.))
}

pub fn menu_line(cx: &App) -> Div {
    div()
        .flex_none()
        .h(px(1.))
        .my(px(4.))
        .bg(hsla(cx.palette().border))
}

pub fn menu_row(row: MenuRow, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let (text, keys) = if row.is_on {
        (palette.text, palette.muted)
    } else {
        (palette.faint, palette.faint)
    };
    let shown = div()
        .id(row.id)
        .debug_selector(move || row.id.to_string())
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .h(px(28.))
        .px_2()
        .rounded(px(6.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(text))
        .child(row.label)
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(keys))
                .child(SharedString::from(row.keys)),
        );
    if row.is_on {
        shown.cursor_pointer().hover(move |style| style.bg(hover))
    } else {
        shown
    }
}
