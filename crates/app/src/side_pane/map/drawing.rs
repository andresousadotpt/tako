use gpui::{
    App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled, Window, canvas, point, px,
};

use super::layout::{BEFORE_THE_MARK, Line, LineIs, MARK, Spot};
use crate::theme::{TakoTheme, hsla};

const HOP: f32 = 1.8;
const IMPORT: f32 = 1.2;
const HEAD: f32 = 5.;
const BEFORE_THE_BOX: f32 = 2.;
const DASHES: [f32; 2] = [3., 3.];

struct Stroke {
    through: Vec<Spot>,
    width: f32,
    color: Hsla,
    is_dashed: bool,
}

impl Stroke {
    fn draw(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let at = |spot: &Spot| -> Point<Pixels> { bounds.origin + point(px(spot.x), px(spot.y)) };
        let Some((first, rest)) = self.through.split_first() else {
            return;
        };
        let mut path = PathBuilder::stroke(px(self.width));
        if self.is_dashed {
            path = path.dash_array(&DASHES.map(px));
        }
        path.move_to(at(first));
        for spot in rest {
            path.line_to(at(spot));
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, self.color);
        }
    }
}

pub fn lines(lines: &[Line], mark: Option<Spot>, cx: &App) -> impl IntoElement + use<> {
    let palette = cx.palette();
    let (hop, import) = (hsla(palette.tako_blue_text), hsla(palette.faint));
    let mut strokes: Vec<Stroke> = Vec::new();
    for line in lines {
        let is_a_hop = line.is == LineIs::AHop;
        let (width, color) = if is_a_hop {
            (HOP, hop)
        } else {
            (IMPORT, import)
        };
        let stroke = |through: Vec<Spot>| Stroke {
            through,
            width,
            color,
            is_dashed: false,
        };
        let mut through = line.through.clone();
        if is_a_hop {
            stop_before_the_box(&mut through);
        }
        let head = is_a_hop.then(|| arrow_head(&through)).flatten();
        strokes.push(stroke(through));
        strokes.extend(head.map(stroke));
    }
    strokes.extend(mark.map(|mark| {
        let y = mark.y + MARK / 2.;
        let x = mark.x - BEFORE_THE_MARK;
        Stroke {
            through: vec![Spot { x, y }, Spot { x: mark.x, y }],
            width: HOP,
            color: hop,
            is_dashed: true,
        }
    }));
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            for stroke in &strokes {
                stroke.draw(bounds, window);
            }
        },
    )
    .absolute()
    .size_full()
}

fn stop_before_the_box(through: &mut [Spot]) {
    if let [.., before, end] = through {
        let (across, down) = one_step(before, end);
        end.x -= across * BEFORE_THE_BOX;
        end.y -= down * BEFORE_THE_BOX;
    }
}

fn one_step(from: &Spot, to: &Spot) -> (f32, f32) {
    let (across, down) = (to.x - from.x, to.y - from.y);
    let length = across.hypot(down).max(1.);
    (across / length, down / length)
}

fn arrow_head(through: &[Spot]) -> Option<Vec<Spot>> {
    let [.., before, tip] = through else {
        return None;
    };
    let (across, down) = one_step(before, tip);
    let (across, down) = (across * HEAD, down * HEAD);
    let back = |side: f32| Spot {
        x: tip.x - across - down * side,
        y: tip.y - down + across * side,
    };
    Some(vec![back(1.), *tip, back(-1.)])
}
