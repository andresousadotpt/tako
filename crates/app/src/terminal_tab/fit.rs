use gpui::{Pixels, px};

pub const GAP: Pixels = px(4.);

pub fn places_that_fit(
    widths: &[Pixels],
    picked: Option<usize>,
    room: Pixels,
    more_button: Pixels,
) -> Vec<usize> {
    let all: Pixels = widths.iter().map(|width| *width + GAP).sum();
    if all <= room {
        return (0..widths.len()).collect();
    }
    let width_of_picked = picked
        .and_then(|place| widths.get(place))
        .map_or(px(0.), |width| *width + GAP);
    let mut left = room - more_button - width_of_picked;
    let mut places: Vec<usize> = widths
        .iter()
        .enumerate()
        .filter(|(place, _)| Some(*place) != picked)
        .take_while(|(_, width)| {
            left -= **width + GAP;
            left >= px(0.)
        })
        .map(|(place, _)| place)
        .collect();
    places.extend(picked);
    places.sort_unstable();
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    const MORE: Pixels = px(60.);

    fn four_of_100() -> [Pixels; 4] {
        [px(100.); 4]
    }

    #[test]
    fn everything_shows_when_it_fits() {
        let places = places_that_fit(&four_of_100(), Some(1), px(416.), MORE);
        assert_eq!(places, [0, 1, 2, 3]);
    }

    #[test]
    fn the_last_ones_make_room_for_the_button() {
        let places = places_that_fit(&four_of_100(), Some(0), px(415.), MORE);
        assert_eq!(places, [0, 1, 2]);
        let places = places_that_fit(&four_of_100(), Some(0), px(371.), MORE);
        assert_eq!(places, [0, 1]);
    }

    #[test]
    fn the_picked_one_always_shows() {
        let places = places_that_fit(&four_of_100(), Some(3), px(300.), MORE);
        assert_eq!(places, [0, 3]);
        let places = places_that_fit(&four_of_100(), Some(3), px(20.), MORE);
        assert_eq!(places, [3]);
    }
}
