use gpui::prelude::FluentBuilder;
use gpui::{
    App, BoxShadow, Div, ElementId, InteractiveElement, MouseButton, ParentElement, Role,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, point, px,
};

use crate::focus;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

struct Ring {
    gap: f32,
    line: f32,
}

const BUTTON_RING: Ring = Ring {
    gap: 1.5,
    line: 1.5,
};
const TEXT_RING: Ring = Ring { gap: 3., line: 1. };

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Waiting,
    Danger,
    Disabled,
    Ghost,
}

pub trait NamedButton {
    fn button_named(self, name: impl Into<SharedString>) -> Self;
}

impl NamedButton for Stateful<Div> {
    fn button_named(self, name: impl Into<SharedString>) -> Stateful<Div> {
        self.role(Role::Button).aria_label(name)
    }
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let active = hsla(palette.active);
    let ring = focus_ring(BUTTON_RING, cx);
    let label = label.into();
    let is_pressable = !matches!(kind, ButtonKind::Waiting | ButtonKind::Disabled);
    let base = div()
        .id(id)
        .button_named(label.clone())
        .when(is_pressable, is_a_stop_for_tab)
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .px_3()
        .py(px(6.))
        .rounded(px(6.))
        .child(label);
    match kind {
        ButtonKind::Primary => {
            let hover = hsla(palette.primary.mix(palette.background, 0.15));
            base.bg(hsla(palette.primary))
                .text_color(hsla(palette.primary_text))
                .text_role(TextRole::Button, cx)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .focus_visible(move |style| style.shadow(ring))
        }
        ButtonKind::Secondary => {
            let hover = hsla(palette.fill);
            base.bg(hsla(palette.background))
                .border_1()
                .border_color(hsla(palette.border))
                .text_color(hsla(palette.text_soft))
                .text_role(TextRole::Detail, cx)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .focus_visible(move |style| style.border_color(active))
        }
        ButtonKind::Waiting => base
            .bg(hsla(palette.background))
            .border_1()
            .border_color(hsla(palette.border))
            .text_color(hsla(palette.faint))
            .text_role(TextRole::Detail, cx),
        ButtonKind::Danger => {
            let hover = hsla(palette.error.mix(palette.background, 0.15));
            base.bg(hsla(palette.error))
                .text_color(hsla(palette.primary_text))
                .text_role(TextRole::Button, cx)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .focus_visible(move |style| style.shadow(ring))
        }
        ButtonKind::Disabled => base
            .bg(hsla(palette.border))
            .text_color(hsla(palette.faint))
            .text_role(TextRole::Detail, cx),
        ButtonKind::Ghost => {
            let hover = hsla(palette.fill);
            base.text_color(hsla(palette.text_soft))
                .text_role(TextRole::Detail, cx)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .focus_visible(move |style| style.shadow(ring))
        }
    }
}

pub fn is_a_stop_for_tab(element: Stateful<Div>) -> Stateful<Div> {
    element
        .key_context(focus::BUTTON)
        .tab_index(0)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

pub fn text_button(
    element: Stateful<Div>,
    name: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let ring = focus_ring(TEXT_RING, cx);
    is_a_stop_for_tab(element.button_named(name))
        .cursor_pointer()
        .rounded(px(2.))
        .focus_visible(move |style| style.shadow(ring))
}

fn focus_ring(ring: Ring, cx: &App) -> Vec<BoxShadow> {
    let palette = cx.palette();
    let around = |color, width: f32| BoxShadow {
        color: hsla(color),
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(width),
        inset: false,
    };
    vec![
        around(palette.active, ring.gap + ring.line),
        around(palette.background, ring.gap),
    ]
}

pub fn shortcut_hint(keys: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(keys.into())
}
