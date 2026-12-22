use gpui::{App, Div, InteractiveElement, Styled, div, px};

use crate::theme::{TakoTheme, hsla};

const SIZE: f32 = 6.;

pub fn unsaved_dot(selector: &'static str, cx: &App) -> Div {
    div()
        .debug_selector(|| selector.to_string())
        .flex_none()
        .size(px(SIZE))
        .rounded_full()
        .bg(hsla(cx.palette().tako_blue_text))
}
