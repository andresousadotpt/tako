use gpui::{Div, Styled, div, px};

use crate::theme::hsla;
use crate::theme::palette::Color;

pub struct Place {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

pub fn at(place: Place) -> Div {
    div()
        .absolute()
        .left(px(place.left))
        .top(px(place.top))
        .w(px(place.width))
        .h(px(place.height))
}

pub fn line(left: f32, top: f32, width: f32, height: f32, color: Color) -> Div {
    at(Place {
        left,
        top,
        width,
        height,
    })
    .rounded_full()
    .bg(hsla(color))
}
