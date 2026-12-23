use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use gpui::{Bounds, Pixels, Point, ScrollHandle, Size, point, px, size};
use gpui_component::scroll::ScrollbarHandle;

const SCROLL_STEP: Pixels = px(36.);

#[derive(Clone, Default)]
pub struct RowScroll {
    first: Rc<Cell<usize>>,
    leftover: Rc<Cell<Pixels>>,
    heights: Rc<RefCell<Vec<Pixels>>>,
    room: Rc<Cell<Pixels>>,
    track: ScrollHandle,
}

impl RowScroll {
    pub fn track(&self) -> &ScrollHandle {
        &self.track
    }

    pub fn room(&self) -> Pixels {
        self.room.get()
    }

    pub fn to_the_top(&self) {
        self.first.set(0);
        self.leftover.set(px(0.));
    }

    pub fn fit(&self, heights: Vec<Pixels>, room: Pixels) {
        self.heights.replace(heights);
        self.room.set(room);
        self.scroll_to(self.first.get());
    }

    pub fn scrolls(&self) -> bool {
        self.hidden() > px(0.)
    }

    pub fn shown(&self) -> Range<usize> {
        shown_from(self.first.get(), &self.heights.borrow(), self.room.get())
    }

    pub fn reveal(&self, items: Range<usize>) {
        let first = first_to_reveal(
            self.first.get(),
            items,
            &self.heights.borrow(),
            self.room.get(),
        );
        self.first.set(first);
    }

    pub fn scroll_by(&self, distance: Pixels) -> bool {
        let steps = ((self.leftover.get() + distance) / SCROLL_STEP).trunc();
        self.leftover
            .set(self.leftover.get() + distance - SCROLL_STEP * steps);
        let before = self.first.get();
        self.scroll_to(before.saturating_add_signed(-steps as isize));
        self.first.get() != before
    }

    fn hidden(&self) -> Pixels {
        (total(&self.heights.borrow()) - self.room.get()).max(px(0.))
    }

    fn scroll_to(&self, first: usize) {
        let last = last_first(&self.heights.borrow(), self.room.get());
        self.first.set(first.min(last));
    }
}

impl ScrollbarHandle for RowScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.track.bounds()
    }

    fn offset(&self) -> Point<Pixels> {
        let above = total(&self.heights.borrow()[..self.first.get()]);
        point(px(0.), -above.min(self.hidden()))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let first = item_at(-offset.y, &self.heights.borrow());
        self.scroll_to(first);
    }

    fn content_size(&self) -> Size<Pixels> {
        let track = self.track.bounds().size;
        size(track.width, track.height + self.hidden())
    }
}

fn total(heights: &[Pixels]) -> Pixels {
    heights.iter().fold(px(0.), |total, height| total + *height)
}

fn shown_from(first: usize, heights: &[Pixels], room: Pixels) -> Range<usize> {
    let mut used = px(0.);
    let fitting = heights[first..]
        .iter()
        .take_while(|height| {
            used += **height;
            used <= room
        })
        .count();
    first..first + fitting
}

fn last_first(heights: &[Pixels], room: Pixels) -> usize {
    let mut used = px(0.);
    let fitting = heights
        .iter()
        .rev()
        .take_while(|height| {
            used += **height;
            used <= room
        })
        .count();
    if fitting == 0 {
        0
    } else {
        heights.len() - fitting
    }
}

fn first_to_reveal(first: usize, items: Range<usize>, heights: &[Pixels], room: Pixels) -> usize {
    if items.start < first {
        return items.start;
    }
    (first..=items.start)
        .find(|first| shown_from(*first, heights, room).end >= items.end)
        .unwrap_or(items.start)
}

fn item_at(offset: Pixels, heights: &[Pixels]) -> usize {
    let mut top = px(0.);
    for (index, height) in heights.iter().enumerate() {
        if offset < top + *height / 2. {
            return index;
        }
        top += *height;
    }
    heights.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scroll(heights: &[f32], room: f32) -> RowScroll {
        let scroll = RowScroll::default();
        scroll.fit(heights.iter().copied().map(px).collect(), px(room));
        scroll
    }

    #[test]
    fn it_shows_only_whole_rows() {
        let scroll = scroll(&[31., 36., 36., 36.], 110.);
        assert!(scroll.scrolls());
        assert_eq!(scroll.shown(), 0..3);
    }

    #[test]
    fn a_list_that_fits_doesnt_scroll() {
        let scroll = scroll(&[31., 36.], 67.);
        assert!(!scroll.scrolls());
        assert!(!scroll.scroll_by(px(-72.)));
        assert_eq!(scroll.shown(), 0..2);
    }

    #[test]
    fn small_scrolls_add_up_to_a_whole_row() {
        let scroll = scroll(&[36.; 6], 72.);
        assert!(!scroll.scroll_by(px(-20.)));
        assert!(scroll.scroll_by(px(-20.)));
        assert_eq!(scroll.shown(), 1..3);
    }

    #[test]
    fn it_stops_at_the_last_row() {
        let scroll = scroll(&[36.; 6], 72.);
        scroll.scroll_by(px(-3600.));
        assert_eq!(scroll.shown(), 4..6);
        scroll.scroll_by(px(3600.));
        assert_eq!(scroll.shown(), 0..2);
    }

    #[test]
    fn it_scrolls_as_little_as_it_can_to_show_a_row() {
        let scroll = scroll(&[36.; 6], 72.);
        scroll.reveal(2..3);
        assert_eq!(scroll.shown(), 1..3);
        scroll.reveal(2..3);
        assert_eq!(scroll.shown(), 1..3);
        scroll.reveal(0..1);
        assert_eq!(scroll.shown(), 0..2);
    }

    #[test]
    fn dragging_the_scroll_bar_lands_on_a_row() {
        let scroll = scroll(&[36.; 6], 72.);
        scroll.set_offset(point(px(0.), px(-50.)));
        assert_eq!(scroll.offset(), point(px(0.), px(-36.)));
    }

    #[test]
    fn a_shorter_list_moves_the_scroll_back() {
        let scroll = scroll(&[36.; 6], 72.);
        scroll.scroll_by(px(-3600.));
        scroll.fit(vec![px(36.)], px(72.));
        assert_eq!(scroll.shown(), 0..1);
    }
}
