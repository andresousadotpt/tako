use gpui::prelude::FluentBuilder;
use gpui::{App, Div, ParentElement, Styled, div, px};

use crate::theme::{TakoTheme, hsla};

pub const MAP_WIDTH: f32 = 246.;
const MAP_HEIGHT: f32 = 98.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Map {
    Known,
    Fog,
}

struct Area {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    known: Option<usize>,
}

const fn area(left: f32, top: f32, width: f32, height: f32, known: Option<usize>) -> Area {
    Area {
        left,
        top,
        width,
        height,
        known,
    }
}

const AREAS: [Area; 6] = [
    area(0., 0., 96., 58., Some(2)),
    area(0., 61., 96., 37., Some(3)),
    area(99., 0., 80., 98., Some(0)),
    area(182., 0., 64., 46., Some(1)),
    area(182., 49., 32., 49., Some(0)),
    area(217., 49., 29., 49., None),
];

pub fn draw(map: Map, cx: &App) -> Div {
    let palette = cx.palette();
    let areas = AREAS.iter().map(|area| {
        let known = area.known.filter(|_| map == Map::Known);
        let fill = known.map_or(palette.subtle, |place| palette.known[place]);
        div()
            .absolute()
            .left(px(area.left))
            .top(px(area.top))
            .w(px(area.width))
            .h(px(area.height))
            .rounded(px(5.))
            .bg(hsla(fill))
            .when(known.is_none(), |fog| {
                fog.border_1().border_color(hsla(palette.border))
            })
    });
    div()
        .relative()
        .w(px(MAP_WIDTH))
        .h(px(MAP_HEIGHT))
        .children(areas)
}
