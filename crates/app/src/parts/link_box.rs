use gpui::{App, Div, FontFeatures, ParentElement, Styled, div, px};

use crate::labels;
use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 12.;
const LINE: f32 = 16.;
const HEIGHT_WITHOUT_LINES: f32 = 34.;
const FROM_THE_LINK: f32 = 6.;
const FROM_THE_EDGE: f32 = 8.;
const LONGEST_HINT: f32 = 190.;

#[derive(Debug, PartialEq)]
pub struct Place {
    pub left: f32,
    pub top: f32,
    pub lines: Vec<String>,
    pub left_out: usize,
}

pub struct Room {
    pub width: f32,
    pub height: f32,
    pub character: f32,
    pub link_left: f32,
    pub link_top: f32,
    pub link_bottom: f32,
}

pub fn link_box(place: Place, what_a_click_does: &'static str, cx: &App) -> Div {
    let palette = cx.palette();
    let left_out = (place.left_out > 0).then(|| labels::more_characters(place.left_out));
    let line = || {
        div()
            .h(px(LINE))
            .text_role(TextRole::Mono, cx)
            .font_features(FontFeatures::disable_ligatures())
    };
    raised(8., cx)
        .flex_col()
        .items_start()
        .px(px(PADDING - 1.))
        .pt(px(7.))
        .pb(px(8.))
        .whitespace_nowrap()
        .text_color(hsla(palette.text))
        .children(place.lines.into_iter().map(|text| line().child(text)))
        .children(left_out.map(|text| line().text_color(hsla(palette.muted)).child(text)))
        .child(
            div()
                .pt(px(4.))
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(what_a_click_does),
        )
}

#[derive(Clone, Copy)]
enum Side {
    Below,
    Above,
    OverTheLink,
}

impl Room {
    fn space(&self, side: Side) -> f32 {
        match side {
            Side::Below => self.height - FROM_THE_EDGE - FROM_THE_LINK - self.link_bottom,
            Side::Above => self.link_top - FROM_THE_LINK - FROM_THE_EDGE,
            Side::OverTheLink => self.height - 2. * FROM_THE_EDGE,
        }
    }

    fn top_of_box(&self, side: Side, height: f32) -> f32 {
        match side {
            Side::Below => self.link_bottom + FROM_THE_LINK,
            Side::Above => self.link_top - FROM_THE_LINK - height,
            Side::OverTheLink => FROM_THE_EDGE,
        }
    }

    fn roomier_side(&self) -> Side {
        if self.space(Side::Below) >= self.space(Side::Above) {
            Side::Below
        } else {
            Side::Above
        }
    }

    fn characters_per_line(&self) -> Option<usize> {
        let widest = self.width - 2. * (FROM_THE_EDGE + PADDING);
        let characters = (widest / self.character).floor();
        (characters >= 1.).then_some(characters as usize)
    }
}

pub fn place_box(address: &str, room: &Room) -> Option<Place> {
    let per_line = room.characters_per_line()?;
    let mut lines: Vec<String> = address
        .as_bytes()
        .chunks(per_line)
        .map(|line| String::from_utf8_lossy(line).into_owned())
        .collect();
    let lines_that_fit = |side: Side| lines_in(room.space(side), lines.len());
    let lines_with_the_site = site_end(address).div_ceil(per_line);
    let side = [Side::Below, Side::Above]
        .into_iter()
        .find(|side| lines_that_fit(*side) == lines.len())
        .or_else(|| {
            [room.roomier_side(), Side::OverTheLink]
                .into_iter()
                .find(|side| lines_that_fit(*side) >= lines_with_the_site)
        })?;
    let left_out: usize = lines
        .split_off(lines_that_fit(side))
        .iter()
        .map(String::len)
        .sum();
    let longest = lines.iter().map(String::len).max().unwrap_or(0);
    let width = (longest as f32 * room.character).max(LONGEST_HINT) + 2. * PADDING;
    Some(Place {
        left: room
            .link_left
            .min(room.width - FROM_THE_EDGE - width)
            .max(FROM_THE_EDGE),
        top: room.top_of_box(side, box_height(lines.len(), left_out > 0)),
        lines,
        left_out,
    })
}

fn box_height(lines: usize, leaves_some_out: bool) -> f32 {
    HEIGHT_WITHOUT_LINES + LINE * (lines + usize::from(leaves_some_out)) as f32
}

fn lines_in(space: f32, wanted: usize) -> usize {
    if box_height(wanted, false) <= space {
        return wanted;
    }
    let lines = ((space - box_height(0, true)) / LINE).floor().max(0.);
    (lines as usize).min(wanted)
}

fn site_end(address: &str) -> usize {
    let (start, ends) = match address.find("://") {
        Some(scheme) => (scheme + 3, "/?#"),
        None => (0, "?"),
    };
    address[start..]
        .find(|character| ends.contains(character))
        .map_or(address.len(), |end| start + end)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: f32 = 18.;

    fn room(link_row: f32) -> Room {
        Room {
            width: 664.,
            height: 298.,
            character: 7.2,
            link_left: 66.,
            link_top: 12. + ROW * link_row,
            link_bottom: 12. + ROW * (link_row + 1.),
        }
    }

    fn address(length: usize) -> String {
        let site = "https://example.com/";
        format!("{site}{}", "a".repeat(length - site.len()))
    }

    #[test]
    fn a_short_address_goes_under_the_link() {
        let place = place_box(&address(48), &room(4.)).unwrap();
        assert_eq!((place.left, place.top), (66., 108.));
        assert_eq!(place.lines, [address(48)]);
        assert_eq!(place.left_out, 0);
    }

    #[test]
    fn at_the_right_edge_the_box_moves_left() {
        let at_the_edge = Room {
            link_left: 600.,
            ..room(4.)
        };
        let place = place_box(&address(60), &at_the_edge).unwrap();
        assert_eq!(place.left + 60. * 7.2 + 24., 664. - 8.);
    }

    #[test]
    fn at_the_bottom_the_box_goes_above_the_link() {
        let place = place_box(&address(48), &room(14.)).unwrap();
        assert_eq!(place.top + 50. + 6., 12. + ROW * 14.);
    }

    #[test]
    fn a_long_address_goes_over_more_lines() {
        let place = place_box(&address(300), &room(1.)).unwrap();
        assert_eq!(place.lines.concat(), address(300));
        assert_eq!(place.lines.len(), 4);
        assert_eq!(place.left_out, 0);
    }

    #[test]
    fn an_address_that_doesnt_fit_keeps_its_start_and_counts_the_rest() {
        for row in [0., 7., 14.] {
            let place = place_box(&address(2_000), &room(row)).unwrap();
            assert!(place.lines[0].starts_with("https://example.com/"));
            assert_eq!(place.lines.concat().len() + place.left_out, 2_000);
            let height = box_height(place.lines.len(), true);
            assert!(place.top >= 8. && place.top + height <= 290., "row {row}");
        }
    }

    #[test]
    fn the_site_is_never_cut_off() {
        let site = format!("https://{}.example.com", ["bank"; 50].join("."));
        let long = format!("{site}/{}", "a".repeat(2_000));
        let short_pane = Room {
            height: 130.,
            ..room(2.)
        };
        let place = place_box(&long, &short_pane).unwrap();
        assert!(place.lines.concat().contains(".example.com/"));
        let tiny_pane = Room {
            height: 80.,
            ..room(1.)
        };
        assert!(place_box(&long, &tiny_pane).is_none());
    }

    #[test]
    fn a_site_ends_before_its_path() {
        assert_eq!(site_end("https://example.com/a?b"), 19);
        assert_eq!(site_end("mailto:me@example.com?subject=a"), 21);
        assert_eq!(site_end("https://example.com"), 19);
    }
}
