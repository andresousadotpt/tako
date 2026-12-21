use std::f32::consts::{FRAC_PI_2, TAU};

use gpui::{App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled, canvas, point, px};

use crate::theme::palette::Palette;
use crate::theme::{TakoTheme, hsla};

pub const RING_SIZE: f32 = 14.0;
pub const NEAR_LIMIT: f32 = 0.8;
const INNER_RATIO: f32 = 0.55;
const SEGMENTS: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingColors {
    pub used: Hsla,
    pub track: Hsla,
}

pub fn ring_colors(used: f32, palette: &Palette) -> RingColors {
    if used >= NEAR_LIMIT {
        RingColors {
            used: hsla(palette.soon),
            track: hsla(palette.soon_badge),
        }
    } else {
        RingColors {
            used: hsla(palette.tako_blue),
            track: hsla(palette.border),
        }
    }
}

pub fn context_ring(used: f32, cx: &App) -> impl IntoElement {
    let used = used.clamp(0.0, 1.0);
    let colors = ring_colors(used, cx.palette());
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            if let Some(track) = band(bounds, 1.0) {
                window.paint_path(track, colors.track);
            }
            if let Some(filled) = band(bounds, used) {
                window.paint_path(filled, colors.used);
            }
        },
    )
    .size(px(RING_SIZE))
    .flex_none()
}

fn band(bounds: Bounds<Pixels>, fraction: f32) -> Option<gpui::Path> {
    if fraction <= 0.0 {
        return None;
    }
    let center = bounds.center();
    let outer = f32::from(bounds.size.width.min(bounds.size.height)) / 2.0;
    let inner = outer * INNER_RATIO;
    let steps = ((SEGMENTS as f32 * fraction).ceil() as usize).max(1);
    let angle = |step: usize| -FRAC_PI_2 + TAU * fraction * step as f32 / steps as f32;
    let at = |radius: f32, angle: f32| -> Point<Pixels> {
        point(
            center.x + px(radius * angle.cos()),
            center.y + px(radius * angle.sin()),
        )
    };
    let mut points: Vec<Point<Pixels>> = (0..=steps).map(|step| at(outer, angle(step))).collect();
    points.extend((0..=steps).rev().map(|step| at(inner, angle(step))));
    let mut path = PathBuilder::fill();
    path.add_polygon(&points, true);
    path.build().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::palette::{DARK, LIGHT};

    #[test]
    fn the_ring_is_blue_below_the_limit_and_amber_at_it() {
        for palette in [&LIGHT, &DARK] {
            assert_eq!(ring_colors(0.79, palette).used, hsla(palette.tako_blue));
            assert_eq!(ring_colors(0.8, palette).used, hsla(palette.soon));
            assert_eq!(ring_colors(0.8, palette).track, hsla(palette.soon_badge));
        }
    }
}
