use gpui::{App, Div, InteractiveElement, ParentElement, Styled, div};

use crate::labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub fn hidden_characters_note(
    id: String,
    name_of_the_text: &str,
    text: &str,
    cx: &App,
) -> Option<Div> {
    let note = labels::hidden_characters_in(name_of_the_text, text)?;
    Some(
        div()
            .debug_selector(move || id)
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().muted))
            .child(note),
    )
}
