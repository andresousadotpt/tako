use gpui::{Div, ParentElement, Styled, div, px};

use crate::parts::picture_cards::{PICTURE_HEIGHT, PICTURE_WIDTH};
use crate::theme::hsla;
use crate::theme::palette::{Color, DARK, LIGHT, Palette};

const LIGHT_DESKTOP: Desktop = Desktop {
    color: Color(0xDDE3EA),
    picked_line: Color(0x1C4D8D),
    palette: &LIGHT,
};
const DARK_DESKTOP: Desktop = Desktop {
    color: Color(0x33363D),
    picked_line: Color(0x5B8FD6),
    palette: &DARK,
};
const CLOSE_ZOOM_AND_HIDE: [Color; 3] = [Color(0xFF5F57), Color(0xFEBC2E), Color(0x28C840)];
const WINDOW_LEFT: f32 = 18.;
const WINDOW_TOP: f32 = 12.;
const WINDOW_WIDTH: f32 = 132.;
const SIDEBAR_WIDTH: f32 = 38.;
const CORNER: f32 = 7.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looks {
    SameAsMacos,
    Light,
    Dark,
}

struct Desktop {
    color: Color,
    picked_line: Color,
    palette: &'static Palette,
}

struct Place {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

pub fn draw(looks: Looks) -> Div {
    let half = PICTURE_WIDTH / 2.;
    let light_half = || desktop(&LIGHT_DESKTOP, 0.).rounded_l(px(CORNER));
    let dark_half = || desktop(&DARK_DESKTOP, half).rounded_r(px(CORNER));
    let filled = |desktop: Div| desktop.absolute().top_0().h_full();
    match looks {
        Looks::Light => desktop(&LIGHT_DESKTOP, 0.),
        Looks::Dark => desktop(&DARK_DESKTOP, 0.),
        Looks::SameAsMacos => div()
            .child(filled(light_half()).left_0().w(px(half)))
            .child(filled(dark_half()).left(px(half)).right_0()),
    }
}

fn desktop(desktop: &Desktop, shown_from: f32) -> Div {
    div()
        .overflow_hidden()
        .bg(hsla(desktop.color))
        .child(window(desktop).left(px(WINDOW_LEFT - shown_from)))
}

fn window(desktop: &Desktop) -> Div {
    let palette = desktop.palette;
    let sidebar_lines = [24., 18., 22.].into_iter().enumerate().map(|(row, width)| {
        let top = 28. + 8. * row as f32;
        line(6., top, width, 3., palette.border_strong)
    });
    let text_lines = [38., 70., 58.].into_iter().enumerate().map(|(row, width)| {
        let color = if row == 0 {
            palette.border_strong
        } else {
            palette.border
        };
        line(48., 12. + 9. * row as f32, width, 3., color)
    });
    let buttons = CLOSE_ZOOM_AND_HIDE
        .into_iter()
        .enumerate()
        .map(|(place, color)| line(6. + 7. * place as f32, 6., 4., 4., color));
    let composer = Place {
        left: 48.,
        top: 41.,
        width: 76.,
        height: 12.,
    };
    div()
        .absolute()
        .top(px(WINDOW_TOP))
        .w(px(WINDOW_WIDTH))
        .h(px(PICTURE_HEIGHT - WINDOW_TOP))
        .rounded_t(px(6.))
        .border_1()
        .border_b_0()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .h_full()
                .w(px(SIDEBAR_WIDTH))
                .rounded_tl(px(5.))
                .bg(hsla(palette.sidebar)),
        )
        .children(buttons)
        .child(line(6., 18., 26., 5., desktop.picked_line))
        .children(sidebar_lines)
        .children(text_lines)
        .child(
            at(composer)
                .rounded(px(3.))
                .border_1()
                .border_color(hsla(palette.border_strong)),
        )
}

fn line(left: f32, top: f32, width: f32, height: f32, color: Color) -> Div {
    at(Place {
        left,
        top,
        width,
        height,
    })
    .rounded_full()
    .bg(hsla(color))
}

fn at(place: Place) -> Div {
    div()
        .absolute()
        .left(px(place.left))
        .top(px(place.top))
        .w(px(place.width))
        .h(px(place.height))
}
