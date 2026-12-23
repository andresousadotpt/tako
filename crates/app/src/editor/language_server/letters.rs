use gpui::{App, Pixels};

use crate::theme::type_scale::TextRole;

pub fn letter_width(size: Pixels, cx: &App) -> Pixels {
    let text = cx.text_system();
    let font = text.resolve_font(&TextRole::Mono.font(cx));
    text.ch_advance(font, size).unwrap_or(size)
}
