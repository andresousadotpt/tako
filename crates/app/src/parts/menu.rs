use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, App, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    Styled, anchored, deferred, div, px,
};
use gpui_component::{Disableable, Sizable};

use crate::parts::raised::raised;
use crate::parts::toggle::toggle;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const GAP_UNDER_THE_CONTROL: f32 = 3.;
const WINDOW_MARGIN: f32 = 8.;
const PRIORITY: usize = 200;
const PRIORITY_OVER_A_DIALOG: usize = 400;

pub fn under_the_control(menu: impl IntoElement, anchor: Anchor) -> Div {
    under(menu, anchor, PRIORITY)
}

pub fn under_a_control_in_a_dialog(menu: impl IntoElement, anchor: Anchor) -> Div {
    under(menu, anchor, PRIORITY_OVER_A_DIALOG)
}

fn under(menu: impl IntoElement, anchor: Anchor, priority: usize) -> Div {
    let menu = anchored()
        .anchor(anchor)
        .snap_to_window_with_margin(px(WINDOW_MARGIN))
        .child(menu);
    let place = div()
        .absolute()
        .bottom(px(-GAP_UNDER_THE_CONTROL))
        .child(deferred(menu).with_priority(priority));
    match anchor {
        Anchor::TopLeft => place.left_0(),
        _ => place.right_0(),
    }
}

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

pub struct MenuSwitch {
    pub id: &'static str,
    pub label: &'static str,
    pub is_on: bool,
    pub is_checked: bool,
}

pub fn menu_row(row: MenuRow, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let keys = if row.is_on {
        palette.muted
    } else {
        palette.faint
    };
    row_box(row.id, row.label, row.is_on, cx).child(
        div()
            .text_role(TextRole::Small, cx)
            .text_color(hsla(keys))
            .child(SharedString::from(row.keys)),
    )
}

pub fn menu_switch(row: MenuSwitch, cx: &App) -> Stateful<Div> {
    let switch = toggle((row.id, 0usize), row.is_checked, cx)
        .small()
        .tab_stop(false)
        .disabled(!row.is_on);
    let switch = div()
        .debug_selector(move || format!("{}-switch", row.id))
        .child(switch);
    row_box(row.id, row.label, row.is_on, cx).child(switch)
}

fn row_box(id: &'static str, label: &'static str, is_on: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let text = if is_on { palette.text } else { palette.faint };
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .h(px(28.))
        .px_2()
        .rounded(px(6.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(text))
        .child(label)
        .when(is_on, |row| {
            row.cursor_pointer().hover(move |style| style.bg(hover))
        })
}
