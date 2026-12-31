use std::fmt::Write;
use std::sync::Arc;

use gpui::{Image, ImageFormat};
use tako_protocol::progress::Pet;

use crate::labels::progress::MOST_TENTACLES;

type Curve = [(f32, f32); 4];

const LEFT: [Curve; MOST_TENTACLES / 2] = [
    [(21., 31.), (9., 33.), (3., 41.), (7., 49.)],
    [(23., 36.), (13., 42.), (10., 51.), (14., 58.)],
    [(28., 41.), (21., 48.), (18., 57.), (22., 64.)],
    [(34., 43.), (31., 50.), (29., 59.), (32., 67.)],
];
const MIDDLE: f32 = 36.;
const FROM_THE_MIDDLE_OUT: [usize; MOST_TENTACLES] = [3, 4, 2, 5, 1, 6, 0, 7];
const BOX: &str = "#1C4D8D";
const WHITE: &str = "#FFFFFF";
const PALE: &str = "#7F9BC0";
const STILL_TO_GROW: &str = "#5F81AF";
const FACE: &str = "#262628";

pub fn octopus(pet: &Pet) -> Arc<Image> {
    let svg = svg(pet);
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
}

fn svg(pet: &Pet) -> String {
    let still_to_grow =
        format!("stroke=\"{STILL_TO_GROW}\" stroke-width=\"1.6\" stroke-dasharray=\"2.5 3\"");
    let grown = |color: &str| format!("stroke=\"{color}\" stroke-width=\"6\"");
    let count = pet.tentacles.len().min(MOST_TENTACLES);
    let (has_grown, not_yet) = FROM_THE_MIDDLE_OUT.split_at(count);
    let mut tentacles = String::new();
    for place in not_yet {
        add(&mut tentacles, *place, &still_to_grow);
    }
    for (place, tentacle) in has_grown.iter().zip(&pet.tentacles) {
        let color = if tentacle.check_is_due { PALE } else { WHITE };
        add(&mut tentacles, *place, &grown(color));
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"84\" height=\"84\" viewBox=\"0 0 84 84\">\
         <rect width=\"84\" height=\"84\" rx=\"16.8\" fill=\"{BOX}\"/>\
         <g transform=\"translate(6 5)\" fill=\"none\" stroke-linecap=\"round\">{tentacles}\
         <ellipse cx=\"36\" cy=\"25\" rx=\"19\" ry=\"20\" fill=\"{WHITE}\"/>\
         <ellipse cx=\"30.2\" cy=\"25.5\" rx=\"2.2\" ry=\"3.5\" fill=\"{FACE}\"/>\
         <ellipse cx=\"41.8\" cy=\"25.5\" rx=\"2.2\" ry=\"3.5\" fill=\"{FACE}\"/>\
         <path d=\"M32.6 31.5q3.4 3.4 6.8 0\" stroke=\"{FACE}\" stroke-width=\"1.1\"/></g></svg>"
    )
}

fn add(tentacles: &mut String, place: usize, stroke: &str) {
    let [start, first, second, end] = curve(place).map(|(x, y)| format!("{x} {y}"));
    let _ = write!(
        tentacles,
        "<path d=\"M{start}C{first} {second} {end}\" {stroke}/>"
    );
}

fn curve(place: usize) -> Curve {
    match LEFT.get(place) {
        Some(curve) => *curve,
        None => LEFT[MOST_TENTACLES - 1 - place].map(|(x, y)| (2. * MIDDLE - x, y)),
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::progress::Tentacle;

    use super::*;

    fn pet(pale: &[bool]) -> Pet {
        let tentacles = pale.iter().map(|check_is_due| Tentacle {
            concept: "retries".to_string(),
            check_is_due: *check_is_due,
        });
        Pet {
            tentacles: tentacles.collect(),
            ..Pet::default()
        }
    }

    fn drawn(pale: &[bool]) -> (usize, usize, usize) {
        let svg = svg(&pet(pale));
        let count = |color: &str| svg.matches(&format!("stroke=\"{color}\"")).count();
        (count(WHITE), count(PALE), count(STILL_TO_GROW))
    }

    #[test]
    fn it_has_one_tentacle_for_each_concept_and_eight_at_most() {
        assert_eq!(drawn(&[]), (0, 0, 8));
        assert_eq!(drawn(&[false; 5]), (5, 0, 3));
        assert_eq!(drawn(&[false; 12]), (8, 0, 0));
    }

    #[test]
    fn a_tentacle_with_a_check_due_is_paler() {
        assert_eq!(drawn(&[false, true, false, true, false]), (3, 2, 3));
    }

    #[test]
    fn the_right_side_mirrors_the_left() {
        let (left, right) = (curve(0), curve(7));
        for (one, other) in left.iter().zip(&right) {
            assert_eq!((one.0 + other.0, one.1), (72., other.1));
        }
    }
}
