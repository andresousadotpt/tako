use gpui::{App, Hsla, SharedString, TextRun, Window, px};

use crate::theme::type_scale::TextRole;

pub fn text_width(text: &str, role: TextRole, window: &Window, cx: &App) -> f32 {
    let text = SharedString::from(text.to_string());
    let run = TextRun {
        len: text.len(),
        font: role.font(cx),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = px(role.style().size);
    let line = window.text_system().shape_line(text, size, &[run], None);
    f32::from(line.width).ceil()
}
