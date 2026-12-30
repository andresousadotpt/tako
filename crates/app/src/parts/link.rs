use gpui::{App, Div, InteractiveElement, ParentElement, SharedString, Stateful, Styled, div};

use super::button::text_button;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn link(id: &'static str, label: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let label = label.into();
    let text = div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex_none()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(label.clone());
    text_button(text, label, cx)
}
