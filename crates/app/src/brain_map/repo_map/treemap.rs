#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

pub struct Packed {
    pub places: Vec<Place>,
    pub folded: usize,
}

const GAP: f32 = 4.;
const NARROWEST: f32 = 78.;
const LOWEST: f32 = 34.;
const MOST_SHOWN: usize = 24;

impl Place {
    pub const fn at_the_corner(width: f32, height: f32) -> Place {
        Place {
            left: 0.,
            top: 0.,
            width,
            height,
        }
    }

    fn shorter_side(self) -> f32 {
        self.width.min(self.height)
    }

    fn is_wide(self) -> bool {
        self.width >= self.height
    }

    fn has_room_for_a_name(&self) -> bool {
        self.width >= NARROWEST && self.height >= LOWEST
    }

    fn without_the_gap(self) -> Place {
        Place {
            width: self.width - GAP,
            height: self.height - GAP,
            ..self
        }
    }
}

pub fn pack(largest_first: &[u32], already_folded: u32, width: f32, height: f32) -> Packed {
    let room = Place::at_the_corner(width + GAP, height + GAP);
    let count = largest_first.len();
    let mut shown = count.min(MOST_SHOWN);
    loop {
        let folded = &largest_first[shown..];
        let mut sizes: Vec<f32> = largest_first[..shown]
            .iter()
            .map(|own| size(*own))
            .collect();
        let rest = already_folded + folded.iter().sum::<u32>();
        let has_a_rest = !folded.is_empty() || already_folded > 0;
        if has_a_rest {
            sizes.push(size(rest));
        }
        let places = squarified(&sizes, room);
        let places: Vec<Place> = places.into_iter().map(Place::without_the_gap).collect();
        if shown <= 1 || places.iter().all(Place::has_room_for_a_name) {
            return Packed {
                places,
                folded: folded.len(),
            };
        }
        shown -= 1;
    }
}

fn size(lines: u32) -> f32 {
    lines.max(1) as f32
}

fn squarified(sizes: &[f32], room: Place) -> Vec<Place> {
    let total: f32 = sizes.iter().sum();
    let scale = room.width * room.height / total;
    let areas: Vec<f32> = sizes.iter().map(|own| own * scale).collect();
    let mut places = Vec::with_capacity(areas.len());
    let mut left = room;
    let mut rest = areas.as_slice();
    while !rest.is_empty() {
        let (row, after) = rest.split_at(squarest_row(rest, left.shorter_side()));
        left = place_a_row(row, left, &mut places);
        rest = after;
    }
    places
}

fn squarest_row(areas: &[f32], side: f32) -> usize {
    let mut count = 1;
    while count < areas.len()
        && longest_shape(&areas[..=count], side) <= longest_shape(&areas[..count], side)
    {
        count += 1;
    }
    count
}

fn longest_shape(row: &[f32], side: f32) -> f32 {
    let depth = row.iter().sum::<f32>() / side;
    let shape = |area: &f32| {
        let length = area / depth;
        (depth / length).max(length / depth)
    };
    row.iter().map(shape).fold(1., f32::max)
}

fn place_a_row(row: &[f32], room: Place, places: &mut Vec<Place>) -> Place {
    let depth = row.iter().sum::<f32>() / room.shorter_side();
    let mut along = 0.;
    for area in row {
        let length = area / depth;
        places.push(if room.is_wide() {
            Place {
                left: room.left,
                top: room.top + along,
                width: depth,
                height: length,
            }
        } else {
            Place {
                left: room.left + along,
                top: room.top,
                width: length,
                height: depth,
            }
        });
        along += length;
    }
    if room.is_wide() {
        Place {
            left: room.left + depth,
            width: (room.width - depth).max(0.),
            ..room
        }
    } else {
        Place {
            top: room.top + depth,
            height: (room.height - depth).max(0.),
            ..room
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: f32 = 760.;
    const HEIGHT: f32 = 250.;

    fn overlap(one: &Place, other: &Place) -> bool {
        one.left < other.left + other.width
            && other.left < one.left + one.width
            && one.top < other.top + other.height
            && other.top < one.top + one.height
    }

    #[test]
    fn boxes_fill_the_room_and_never_overlap() {
        let packed = pack(&[600, 400, 300, 200, 100, 100], 0, WIDTH, HEIGHT);
        assert_eq!((packed.places.len(), packed.folded), (6, 0));
        for (index, one) in packed.places.iter().enumerate() {
            assert!(one.left >= 0. && one.left + one.width <= WIDTH + 0.01);
            assert!(one.top >= 0. && one.top + one.height <= HEIGHT + 0.01);
            for other in &packed.places[index + 1..] {
                assert!(!overlap(one, other), "{one:?} {other:?}");
            }
        }
    }

    #[test]
    fn a_box_with_twice_the_lines_is_twice_as_large() {
        let packed = pack(&[200, 100], 0, WIDTH, HEIGHT);
        let area = |place: &Place| (place.width + GAP) * (place.height + GAP);
        let [large, small] = packed.places[..] else {
            panic!("two boxes");
        };
        assert!((area(&large) / area(&small) - 2.).abs() < 0.01);
    }

    #[test]
    fn boxes_too_small_for_a_name_go_in_one_box() {
        let sizes = [900, 500, 300, 9, 8, 7, 6, 5, 4, 3, 2, 1];
        let packed = pack(&sizes, 0, WIDTH, HEIGHT);
        assert!(packed.folded > 1);
        assert_eq!(packed.places.len(), sizes.len() - packed.folded + 1);
    }

    #[test]
    fn one_box_takes_it_all_and_no_box_is_no_place() {
        let one = pack(&[0], 0, WIDTH, HEIGHT);
        assert_eq!(one.places, [Place::at_the_corner(WIDTH, HEIGHT)]);
        assert!(pack(&[], 0, WIDTH, HEIGHT).places.is_empty());
    }
}
