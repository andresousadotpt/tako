use gpui::{Bounds, Pixels, Size, px};

use crate::editor::language_server::at_the_line::{FROM_THE_EDGE, Side, left_edge};
use crate::parts::completion_list::{AROUND_THE_ROWS, GAP, LINE_OF_DOCS, ROW, WIDTH, height_of};

const MOST_ROWS: usize = 9;
const TALLEST_DOCS: Pixels = px(240.);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub side: Side,
    pub left: Pixels,
    pub width: Pixels,
    pub rows: usize,
    pub docs_go: DocsGo,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DocsGo {
    BesideTheList { tallest: Pixels },
    OnOneLine,
}

impl Place {
    pub fn at(word: Bounds<Pixels>, window: Size<Pixels>, count: usize) -> Place {
        let right_edge = window.width - FROM_THE_EDGE;
        let width = WIDTH.min(right_edge - FROM_THE_EDGE);
        let left = left_edge(word).min(right_edge - width);
        let fits_beside = left_edge(word) + WIDTH + GAP + WIDTH <= right_edge;
        let line_of_docs = if fits_beside {
            px(0.)
        } else {
            GAP + LINE_OF_DOCS
        };
        let most = count.min(MOST_ROWS);
        let height = height_of(most) + line_of_docs;
        let above = Side::Above.room(word, window.height);
        let below = Side::Below.room(word, window.height);
        let (side, room) = if height <= below || below >= above {
            (Side::Below, below)
        } else {
            (Side::Above, above)
        };
        let fit = ((room - line_of_docs - AROUND_THE_ROWS) / ROW).max(1.) as usize;
        Place {
            side,
            left,
            width,
            rows: most.min(fit),
            docs_go: if fits_beside {
                DocsGo::BesideTheList {
                    tallest: TALLEST_DOCS.min(room),
                }
            } else {
                DocsGo::OnOneLine
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, size};

    use super::*;

    const WINDOW: Size<Pixels> = Size {
        width: px(1440.),
        height: px(900.),
    };

    fn at(x: f32, y: f32, window: Size<Pixels>, count: usize) -> Place {
        let word = Bounds::new(point(px(x), px(y)), size(px(0.), px(22.)));
        Place::at(word, window, count)
    }

    #[test]
    fn docs_go_beside_the_list_only_when_both_fit() {
        let beside = DocsGo::BesideTheList { tallest: px(240.) };
        assert_eq!(at(801., 400., WINDOW, 3).docs_go, beside);
        assert_eq!(at(802., 400., WINDOW, 3).docs_go, DocsGo::OnOneLine);
    }

    #[test]
    fn the_list_is_never_narrower_near_the_right_edge() {
        for x in [400., 1204., 1430.] {
            assert_eq!(at(x, 400., WINDOW, 3).width, px(320.), "{x}");
        }
        let small = size(px(300.), px(900.));
        assert_eq!(at(200., 400., small, 3).width, px(284.));
    }

    #[test]
    fn the_list_moves_left_to_stay_8_px_from_the_right_edge() {
        assert_eq!(at(1125., 400., WINDOW, 3).left, px(1112.));
        for x in [1126., 1130., 1133., 1134., 1430.] {
            assert_eq!(at(x, 400., WINDOW, 3).left, px(1112.), "{x}");
        }
    }

    #[test]
    fn the_list_goes_above_the_line_when_it_doesnt_fit_below() {
        assert_eq!(at(400., 781., WINDOW, 3).side, Side::Below);
        assert_eq!(at(400., 782., WINDOW, 3).side, Side::Above);
        assert_eq!(at(400., 782., WINDOW, 2).side, Side::Below);
    }

    #[test]
    fn the_line_of_docs_needs_room_too() {
        assert_eq!(at(1300., 743., WINDOW, 3).side, Side::Below);
        assert_eq!(at(1300., 744., WINDOW, 3).side, Side::Above);
    }

    #[test]
    fn a_long_list_shows_the_rows_that_fit() {
        assert_eq!(at(400., 400., WINDOW, 50).rows, 9);
        assert_eq!(at(400., 400., WINDOW, 4).rows, 4);
        let low = size(px(1440.), px(300.));
        let place = at(400., 100., low, 50);
        assert_eq!((place.side, place.rows), (Side::Below, 6));
        let tallest = px(300. - 8. - 122. - 3.);
        assert_eq!(place.docs_go, DocsGo::BesideTheList { tallest });
        let flat = size(px(1440.), px(40.));
        assert_eq!(at(400., 10., flat, 50).rows, 1);
    }
}
