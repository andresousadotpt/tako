use gpui::{App, Div, ParentElement, Styled, div, px};

use crate::labels::practice::NO_AI_DRILL;
use crate::settings_page::pictures::place::{Place, at, line};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TOP: f32 = 14.;
const HEIGHT: f32 = 44.;
const ITEM_WIDTH: f32 = 44.;
const DRILL_WIDTH: f32 = 94.;
const LEFTS: [f32; 3] = [12., 62., 112.];
const TINY: f32 = 7.;
const CLOCK: f32 = 14.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    WithoutDrills,
    WithADrill,
}

pub fn draw(shelf: Shelf, cx: &App) -> Div {
    let [first, second, third] = LEFTS;
    let page = div().bg(hsla(cx.palette().background));
    match shelf {
        Shelf::WithoutDrills => page.children([first, second, third].map(|left| item(left, cx))),
        Shelf::WithADrill => page.child(item(first, cx)).child(drill(second, cx)),
    }
}

fn card(left: f32, width: f32) -> Div {
    let place = Place {
        left,
        top: TOP,
        width,
        height: HEIGHT,
    };
    at(place).rounded(px(5.))
}

fn item(left: f32, cx: &App) -> Div {
    let palette = cx.palette();
    let said = |top: f32, width: f32, height: f32| line(6., top, width, height, palette.border);
    card(left, ITEM_WIDTH)
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .child(said(8., 24., 4.))
        .child(said(16., 30., 4.))
        .child(said(30., 16., 5.))
}

fn drill(left: f32, cx: &App) -> Div {
    let palette = cx.palette();
    card(left, DRILL_WIDTH)
        .bg(hsla(palette.band))
        .flex()
        .flex_col()
        .pt(px(6.))
        .child(
            div()
                .px(px(7.))
                .text_role(TextRole::Section, cx)
                .text_size(px(TINY))
                .line_height(px(9.))
                .text_color(hsla(palette.band_blue))
                .child(NO_AI_DRILL),
        )
        .child(
            div()
                .text_center()
                .text_role(TextRole::Mono, cx)
                .text_size(px(CLOCK))
                .line_height(px(22.))
                .text_color(hsla(palette.band_text))
                .child("05:00"),
        )
}
