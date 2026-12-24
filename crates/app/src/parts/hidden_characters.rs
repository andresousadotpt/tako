use gpui::{App, Div, InteractiveElement, ParentElement, Styled, div};

use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn hidden_characters_note(id: String, note: Option<String>, cx: &App) -> Option<Div> {
    note.map(|note| {
        div()
            .debug_selector(move || id)
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().muted))
            .child(note)
    })
}
