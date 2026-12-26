use gpui::{App, BoxShadow, Div, Hsla, Pixels, Styled, div, point, px};

use crate::theme::{TakoTheme, hsla};

pub fn raised(corners: f32, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .rounded(px(corners))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.raised))
        .shadow(shadow(px(8.), px(24.), cx))
}

pub fn lifted(element: Div, cx: &App) -> Div {
    let palette = cx.palette();
    element
        .border_1()
        .border_color(hsla(palette.active))
        .bg(hsla(palette.raised))
        .shadow(shadow(px(6.), px(16.), cx))
}

fn shadow(down: Pixels, blur_radius: Pixels, cx: &App) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: Hsla::black().opacity(cx.palette().shadow_alpha),
        offset: point(px(0.), down),
        blur_radius,
        spread_radius: px(0.),
        inset: false,
    }]
}
