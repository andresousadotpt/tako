use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROW_PADDING: f32 = 5.;
const MARK: f32 = 14.;
const DOT: f32 = 5.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RowStyle {
    Plain,
    Ruled,
}

pub type OnPick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub struct RadioRow {
    pub label: SharedString,
    pub detail: SharedString,
    pub is_picked: bool,
    pub is_a_risk: bool,
    pub can_pick: bool,
}

pub fn radio_list(
    id: &'static str,
    style: RowStyle,
    rows: impl IntoIterator<Item = RadioRow>,
    on_pick: OnPick,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .overflow_hidden()
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .children(rows.into_iter().enumerate().map(|(place, row)| {
            let on_pick = Rc::clone(&on_pick);
            let can_pick = row.can_pick;
            radio_row(id, place, row, cx)
                .when(style == RowStyle::Ruled, |row| {
                    row.items_center().when(place > 0, |row| {
                        row.border_t_1().border_color(hsla(palette.border))
                    })
                })
                .when(can_pick, |row| {
                    row.cursor_pointer()
                        .on_click(move |_, window, cx| on_pick(place, window, cx))
                })
        }))
}

fn radio_row(id: &'static str, place: usize, row: RadioRow, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let role = if row.is_picked {
        TextRole::Label
    } else {
        TextRole::Body
    };
    let label = if row.can_pick {
        palette.text
    } else {
        palette.faint
    };
    let detail = if row.is_a_risk {
        palette.soon
    } else {
        palette.muted
    };
    let shown = div()
        .id((id, place))
        .debug_selector(move || format!("{id}-{place}"))
        .flex()
        .items_start()
        .gap(px(10.))
        .px_3()
        .py(px(ROW_PADDING))
        .child(mark(&row, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(3.))
                .child(
                    div()
                        .text_role(role, cx)
                        .text_color(hsla(label))
                        .child(row.label),
                )
                .child(
                    div()
                        .when(!row.can_pick, |why| {
                            why.debug_selector(move || format!("{id}-{place}-cant-pick"))
                        })
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(detail))
                        .child(row.detail),
                ),
        );
    if row.is_picked {
        shown.bg(hsla(palette.ice))
    } else {
        shown
    }
}

fn mark(row: &RadioRow, cx: &App) -> Div {
    let palette = cx.palette();
    let circle = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(MARK))
        .rounded_full();
    if row.is_picked {
        circle.bg(hsla(palette.tako_blue)).child(
            div()
                .size(px(DOT))
                .rounded_full()
                .bg(hsla(palette.on_tako_blue)),
        )
    } else if row.can_pick {
        circle
            .border_1()
            .border_color(hsla(palette.faint))
            .bg(hsla(palette.background))
    } else {
        circle
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
    }
}
