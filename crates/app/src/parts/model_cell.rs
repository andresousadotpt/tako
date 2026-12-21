use gpui::{App, Div, ParentElement, SharedString, Styled, div};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn model_cell(
    model: impl Into<SharedString>,
    source: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text_soft))
                .child(model.into()),
        )
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(source.into()),
        )
}
