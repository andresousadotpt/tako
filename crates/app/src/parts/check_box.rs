use gpui::prelude::FluentBuilder;
use gpui::{App, Div, ElementId, InteractiveElement, ParentElement, Stateful, Styled, div, px};
use gpui_component::{Icon, IconName};

use crate::theme::{TakoTheme, hsla};

const SIZE: f32 = 14.;
const CHECK: f32 = 10.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckBoxState {
    On,
    Off,
    Locked { is_checked: bool },
    CantBeOn,
}

impl CheckBoxState {
    fn is_checked(self) -> bool {
        matches!(
            self,
            CheckBoxState::On | CheckBoxState::Locked { is_checked: true }
        )
    }
}

pub fn check_box(id: impl Into<ElementId>, state: CheckBoxState, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let is_locked = matches!(
        state,
        CheckBoxState::Locked { .. } | CheckBoxState::CantBeOn
    );
    let (fill, border, check) = match state {
        CheckBoxState::On => (palette.tako_blue, palette.tako_blue, palette.on_tako_blue),
        CheckBoxState::Off => (
            palette.background,
            palette.border_strong,
            palette.background,
        ),
        CheckBoxState::Locked { .. } => (palette.border, palette.border, palette.muted),
        CheckBoxState::CantBeOn => (palette.subtle, palette.border, palette.subtle),
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(SIZE))
        .rounded(px(4.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(fill))
        .when(!is_locked, |check_box| {
            check_box.tab_index(0).cursor_pointer()
        })
        .when(state.is_checked(), |check_box| {
            check_box.child(
                Icon::new(IconName::Check)
                    .size(px(CHECK))
                    .text_color(hsla(check)),
            )
        })
}
