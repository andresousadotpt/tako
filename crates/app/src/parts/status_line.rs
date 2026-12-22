use gpui::{App, Div, ParentElement, SharedString, Styled, div, px};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 24.;

pub fn status_line(place: SharedString, note: Option<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(14.))
        .h(px(HEIGHT))
        .px(px(14.))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::Small, cx)
        .text_color(hsla(palette.muted))
        .child(place)
        .children(note.map(|note| {
            div()
                .min_w_0()
                .truncate()
                .text_color(hsla(palette.label))
                .child(note)
        }))
}
