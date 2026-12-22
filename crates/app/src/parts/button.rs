use gpui::{
    App, Div, ElementId, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div, px,
};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Waiting,
    Danger,
    Disabled,
    Ghost,
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let base = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .px_3()
        .py(px(6.))
        .rounded(px(6.))
        .child(label.into());
    match kind {
        ButtonKind::Primary => {
            let hover = hsla(palette.primary.mix(palette.background, 0.15));
            base.bg(hsla(palette.primary))
                .text_color(hsla(palette.primary_text))
                .text_role(TextRole::Button, cx)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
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
        }
    }
}

pub fn shortcut_hint(keys: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(cx.palette().muted))
        .child(keys.into())
}
