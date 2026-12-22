use std::ops::Range;
use std::ptr;

use super::GhosttyCore;
use super::encode::to_vec;
use super::sys::{self, terminal_data};
use crate::address::{can_be_in_a_link, find_address, read_address};
use crate::core::{Cell, Link, LinkCells};

const MOST_CELLS_EACH_WAY: usize = 8_192;
const USUAL_CODEPOINTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spot {
    row: u32,
    column: u16,
}

#[derive(Clone, Copy)]
enum Way {
    Back,
    On,
}

struct FoundText {
    address: Vec<u8>,
    spots: Vec<Spot>,
}

impl GhosttyCore {
    pub(super) fn find_link_at(&self, cell: Cell) -> Option<Link> {
        let first_shown = self.first_shown_row();
        let at = Spot {
            row: first_shown + u32::from(cell.row.min(self.size.rows - 1)),
            column: cell.column.min(self.size.columns - 1),
        };
        let found = self
            .link_a_program_set(at)
            .or_else(|| self.link_in_text(at))?;
        let address = read_address(&found.address);
        Some(Link {
            address: address.text,
            opens: address.opens,
            cells: self.shown_cells(&found.spots, first_shown),
        })
    }

    fn link_a_program_set(&self, at: Spot) -> Option<FoundText> {
        let address = self.set_address(at);
        if address.is_empty() {
            return None;
        }
        let has_the_address = |spot: Spot| (self.set_address(spot) == address).then_some(());
        let shown = self.shown_rows();
        let step = |spot: Spot, way: Way| {
            self.beside(spot, way)
                .filter(|next| shown.contains(&next.row))
        };
        let spots = walk(at, step, has_the_address)?;
        Some(FoundText {
            spots: spots.into_iter().map(|(spot, ())| spot).collect(),
            address,
        })
    }

    fn link_in_text(&self, at: Spot) -> Option<FoundText> {
        let step = |spot: Spot, way: Way| self.beside_on_the_same_line(spot, way);
        let cells = walk(at, step, |spot| self.text_in_a_link(spot))?;
        if cells.len() >= MOST_CELLS_EACH_WAY {
            return None;
        }
        let word: String = cells.iter().map(|(_, text)| text.as_str()).collect();
        let place = find_address(&word)?;
        let mut from = 0;
        let mut spots = Vec::new();
        for (spot, text) in &cells {
            if place.contains(&from) {
                spots.push(*spot);
            }
            from += text.len();
        }
        let is_a_link = spots.contains(&at) && read_address(word[place.clone()].as_bytes()).opens;
        is_a_link.then(|| FoundText {
            address: word[place].as_bytes().to_vec(),
            spots,
        })
    }

    fn first_shown_row(&self) -> u32 {
        let scrollbar = self.get(terminal_data::SCROLLBAR, sys::Scrollbar::default());
        scrollbar
            .and_then(|scrollbar| u32::try_from(scrollbar.offset).ok())
            .unwrap_or(0)
    }

    fn shown_rows(&self) -> Range<u32> {
        let first = self.first_shown_row();
        first..first + u32::from(self.size.rows)
    }

    fn shown_cells(&self, spots: &[Spot], first_shown: u32) -> Vec<LinkCells> {
        let shown = first_shown..first_shown + u32::from(self.size.rows);
        let mut cells: Vec<LinkCells> = Vec::new();
        for spot in spots.iter().filter(|spot| shown.contains(&spot.row)) {
            let row = u16::try_from(spot.row - first_shown).unwrap_or(u16::MAX);
            match cells.last_mut() {
                Some(last) if last.row == row => last.columns.end = spot.column + 1,
                _ => cells.push(LinkCells {
                    row,
                    columns: spot.column..spot.column + 1,
                }),
            }
        }
        cells
    }

    fn beside(&self, spot: Spot, way: Way) -> Option<Spot> {
        let last_column = self.size.columns - 1;
        match way {
            Way::On if spot.column < last_column => Some(Spot {
                column: spot.column + 1,
                ..spot
            }),
            Way::On => Some(Spot {
                row: spot.row + 1,
                column: 0,
            }),
            Way::Back if spot.column > 0 => Some(Spot {
                column: spot.column - 1,
                ..spot
            }),
            Way::Back => Some(Spot {
                row: spot.row.checked_sub(1)?,
                column: last_column,
            }),
        }
    }

    fn beside_on_the_same_line(&self, spot: Spot, way: Way) -> Option<Spot> {
        let next = self.beside(spot, way)?;
        let upper = spot.row.min(next.row);
        (next.row == spot.row || self.wraps(upper)).then_some(next)
    }

    fn wraps(&self, row: u32) -> bool {
        let Some(at) = self.grid_ref_on_screen(Spot { row, column: 0 }) else {
            return false;
        };
        let (mut raw, mut wraps) = (0, false);
        unsafe {
            sys::ghostty_grid_ref_row(&raw const at, &raw mut raw) == sys::SUCCESS
                && sys::ghostty_row_get(raw, sys::ROW_WRAPS, (&raw mut wraps).cast())
                    == sys::SUCCESS
                && wraps
        }
    }

    fn set_address(&self, spot: Spot) -> Vec<u8> {
        let Some(at) = self.grid_ref_on_screen(spot) else {
            return Vec::new();
        };
        to_vec(|buffer, len, written| unsafe {
            sys::ghostty_grid_ref_hyperlink_uri(&raw const at, buffer, len, written)
        })
    }

    fn text_in_a_link(&self, spot: Spot) -> Option<String> {
        let at = self.grid_ref_on_screen(spot)?;
        if belongs_to_a_wide_character(&at) {
            return Some(String::new());
        }
        let text = text_of_cell(&at);
        let is_in_a_link = !text.is_empty() && text.chars().all(can_be_in_a_link);
        is_in_a_link.then_some(text)
    }

    fn grid_ref_on_screen(&self, spot: Spot) -> Option<sys::GridRef> {
        self.grid_ref_at(
            sys::POINT_SCREEN,
            sys::Coordinate {
                column: spot.column,
                row: spot.row,
            },
        )
    }
}

fn walk<T>(
    from: Spot,
    step: impl Fn(Spot, Way) -> Option<Spot>,
    read: impl Fn(Spot) -> Option<T>,
) -> Option<Vec<(Spot, T)>> {
    let go = |way: Way| {
        let mut cells = Vec::new();
        let mut last = from;
        while cells.len() < MOST_CELLS_EACH_WAY
            && let Some(next) = step(last, way)
            && let Some(value) = read(next)
        {
            cells.push((next, value));
            last = next;
        }
        cells
    };
    let first = read(from)?;
    let mut cells = go(Way::Back);
    cells.reverse();
    cells.push((from, first));
    cells.extend(go(Way::On));
    Some(cells)
}

fn belongs_to_a_wide_character(at: &sys::GridRef) -> bool {
    let (mut raw, mut kind) = (0, sys::NARROW);
    let is_read = unsafe {
        sys::ghostty_grid_ref_cell(ptr::from_ref(at), &raw mut raw) == sys::SUCCESS
            && sys::ghostty_cell_get(raw, sys::CELL_WIDTH_KIND, (&raw mut kind).cast())
                == sys::SUCCESS
    };
    is_read && kind != sys::NARROW && kind != sys::WIDE
}

fn text_of_cell(at: &sys::GridRef) -> String {
    let mut codepoints = vec![0; USUAL_CODEPOINTS];
    let (mut code, mut written) = read_codepoints(at, &mut codepoints);
    if code == sys::OUT_OF_SPACE {
        codepoints.resize(written, 0);
        (code, written) = read_codepoints(at, &mut codepoints);
    }
    codepoints.truncate(if code == sys::SUCCESS { written } else { 0 });
    codepoints.into_iter().filter_map(char::from_u32).collect()
}

fn read_codepoints(at: &sys::GridRef, codepoints: &mut [u32]) -> (sys::Code, usize) {
    let mut written = 0;
    let code = unsafe {
        sys::ghostty_grid_ref_graphemes(
            ptr::from_ref(at),
            codepoints.as_mut_ptr(),
            codepoints.len(),
            &raw mut written,
        )
    };
    (code, written)
}
