use gpui::{App, Div, ParentElement, SharedString, Styled, div, px};

use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 12.;
const BORDER: f32 = 1.;
pub const TEXT_STARTS_AT: f32 = PADDING + BORDER;

pub fn reason_card(text: SharedString, detail: Option<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    raised(6., cx)
        .flex_col()
        .gap(px(4.))
        .px(px(PADDING))
        .py(px(6.))
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text))
                .child(text),
        )
        .children(detail.map(|detail| {
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(detail)
        }))
}
