use gpui::{App, BoxShadow, Div, Hsla, Styled, div, point, px};

use crate::theme::{TakoTheme, hsla};

pub fn raised(corners: f32, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .rounded(px(corners))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
        .shadow(vec![BoxShadow {
            color: Hsla::black().opacity(palette.shadow_alpha),
            offset: point(px(0.), px(8.)),
            blur_radius: px(24.),
            spread_radius: px(0.),
            inset: false,
        }])
}
