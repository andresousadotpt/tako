use std::cell::RefCell;
use std::rc::Rc;

use gpui::accesskit::{Node, NodeId, Rect, TextDirection, TextPosition, TextSelection};
use gpui::{A11ySubtreeBuilder, Bounds, Pixels, Role, Window, point, px, size};
use tako_terminal::{Cell, Row, Screen};

use super::TerminalView;
use crate::parts::terminal::{row_height, row_top};

const UNREADABLE: &str = "\u{fffd}";

pub type SharedReading = Rc<RefCell<Reading>>;

#[derive(Default)]
pub struct Reading {
    rows: Vec<ReadRow>,
    selected: Option<(Place, Place)>,
    column_width: f32,
    scale: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    row: usize,
    character: usize,
}

#[derive(Default)]
struct ReadRow {
    text: String,
    characters: Vec<ReadCharacter>,
    area: Bounds<Pixels>,
}

struct ReadCharacter {
    column: u16,
    columns: u16,
    bytes: u8,
}

impl TerminalView {
    pub(super) fn read_for_voiceover(&self, window: &Window) {
        let mut reading = Reading::default();
        if window.is_a11y_active()
            && let (Some(live), Some(area)) = (&self.live, self.area)
        {
            live.read_screen(|screen| reading.read(screen));
            let grid = self.grid.borrow();
            reading.column_width = grid.cell_width().map_or(0., f32::from);
            reading.scale = window.scale_factor();
            for (row, read) in (0..).zip(&mut reading.rows) {
                read.area = Bounds::new(
                    area.origin + point(px(grid.column_left(0)), px(row_top(row))),
                    size(px(reading.column_width * read.columns()), row_height()),
                );
            }
        }
        self.reading.replace(reading);
    }
}

impl Reading {
    fn read(&mut self, screen: &Screen) {
        self.rows = (0..)
            .zip(&screen.rows)
            .map(|(row, shown)| {
                let typed = screen.types_at.filter(|cell| cell.row == row);
                ReadRow::of(shown, typed.map_or(0, |cell| cell.column))
            })
            .collect();
        self.selected = self
            .selection(screen)
            .or_else(|| screen.types_at.map(|cell| self.cursor(cell)));
    }

    fn selection(&self, screen: &Screen) -> Option<(Place, Place)> {
        let selected = |(row, shown): (usize, &Row)| Some((row, shown.selected.clone()?));
        let mut rows = screen.rows.iter().enumerate().filter_map(selected);
        let (first_row, first) = rows.next()?;
        let (last_row, last) = rows.next_back().unwrap_or((first_row, first.clone()));
        Some((
            self.place(first_row, first.start),
            self.place(last_row, last.end),
        ))
    }

    fn cursor(&self, cell: Cell) -> (Place, Place) {
        let place = self.place(usize::from(cell.row), cell.column);
        (place, place)
    }

    fn place(&self, row: usize, column: u16) -> Place {
        let character = self
            .rows
            .get(row)
            .map_or(0, |read| read.character_at(column));
        Place { row, character }
    }

    pub fn tell(&self, builder: &mut A11ySubtreeBuilder) {
        let nodes: Vec<NodeId> = (0..self.rows.len())
            .map(|row| builder.synthetic_node_id(row))
            .collect();
        for (node, row) in nodes.iter().zip(&self.rows) {
            builder.push_child(*node, row.node(self.column_width, self.scale));
        }
        let position = |place: Place| {
            Some(TextPosition {
                node: *nodes.get(place.row)?,
                character_index: place.character,
            })
        };
        let selection = self
            .selected
            .and_then(|(anchor, focus)| Some((position(anchor)?, position(focus)?)));
        if let Some((anchor, focus)) = selection {
            builder
                .parent_node()
                .set_text_selection(TextSelection { anchor, focus });
        }
    }
}

impl ReadRow {
    fn of(row: &Row, typed_until: u16) -> ReadRow {
        let mut read = ReadRow::default();
        for span in &row.spans {
            read.fill_until(span.column);
            if span.look.hidden {
                read.fill_until(span.column + span.columns);
            } else if span.text.is_ascii() {
                for (character, column) in span.text.chars().zip(span.column..) {
                    read.push(character.encode_utf8(&mut [0; 4]), column, 1);
                }
            } else {
                read.push(&span.text, span.column, span.columns);
            }
        }
        read.fill_until(typed_until);
        read.push("\n", read.next_column(), 0);
        read
    }

    fn fill_until(&mut self, column: u16) {
        for blank in self.next_column()..column {
            self.push(" ", blank, 1);
        }
    }

    fn push(&mut self, text: &str, column: u16, columns: u16) {
        let (text, bytes) =
            u8::try_from(text.len()).map_or((UNREADABLE, UNREADABLE.len() as u8), |b| (text, b));
        self.text.push_str(text);
        self.characters.push(ReadCharacter {
            column,
            columns,
            bytes,
        });
    }

    fn next_column(&self) -> u16 {
        self.characters
            .last()
            .map_or(0, |last| last.column + last.columns)
    }

    fn columns(&self) -> f32 {
        f32::from(self.next_column())
    }

    fn character_at(&self, column: u16) -> usize {
        let before = self
            .characters
            .iter()
            .take_while(|character| character.column + character.columns <= column)
            .count();
        before.min(self.characters.len().saturating_sub(1))
    }

    fn node(&self, column_width: f32, scale: f32) -> Node {
        let width = |columns: u16| f32::from(columns) * column_width * scale;
        let each = |measure: &dyn Fn(&ReadCharacter) -> f32| {
            self.characters.iter().map(measure).collect::<Vec<f32>>()
        };
        let mut node = Node::new(Role::TextRun);
        node.set_value(self.text.as_str());
        node.set_text_direction(TextDirection::LeftToRight);
        node.set_character_lengths(
            self.characters
                .iter()
                .map(|character| character.bytes)
                .collect::<Vec<u8>>(),
        );
        node.set_character_positions(each(&|character| width(character.column)));
        node.set_character_widths(each(&|character| width(character.columns)));
        let area = self.area;
        let scaled = |length: Pixels| f64::from(f32::from(length) * scale);
        node.set_bounds(Rect {
            x0: scaled(area.left()),
            y0: scaled(area.top()),
            x1: scaled(area.right()),
            y1: scaled(area.bottom()),
        });
        node
    }
}

#[cfg(test)]
mod tests {
    use tako_terminal::{Look, Span};

    use super::*;

    fn span(column: u16, columns: u16, text: &str) -> Span {
        Span {
            column,
            columns,
            text: text.to_string(),
            look: Look::default(),
        }
    }

    fn row(spans: Vec<Span>) -> Row {
        Row {
            spans,
            ..Row::default()
        }
    }

    fn reading(rows: Vec<Row>, types_at: Option<Cell>) -> Reading {
        let mut reading = Reading::default();
        reading.read(&Screen {
            rows,
            types_at,
            ..Screen::default()
        });
        reading
    }

    fn place(row: usize, character: usize) -> Place {
        Place { row, character }
    }

    #[test]
    fn each_row_ends_with_a_line_break_and_keeps_its_gaps() {
        let read = ReadRow::of(&row(vec![span(0, 3, "git"), span(5, 2, "字")]), 0);
        assert_eq!(read.text, "git  字\n");
        let bytes: Vec<u8> = read.characters.iter().map(|one| one.bytes).collect();
        assert_eq!(bytes, [1, 1, 1, 1, 1, 3, 1]);
        assert_eq!(ReadRow::of(&row(vec![]), 0).text, "\n");
    }

    #[test]
    fn text_that_you_cant_see_isnt_read() {
        let mut secret = span(2, 6, "secret");
        secret.look.hidden = true;
        let read = ReadRow::of(&row(vec![span(0, 2, "a:"), secret, span(8, 1, "b")]), 0);
        assert_eq!(read.text, "a:      b\n");
    }

    #[test]
    fn a_character_too_long_to_read_is_replaced() {
        let read = ReadRow::of(
            &row(vec![span(0, 1, &format!("e{}", "\u{301}".repeat(200)))]),
            0,
        );
        assert_eq!(read.text, "\u{fffd}\n");
        assert_eq!(read.characters[0].bytes, 3);
    }

    #[test]
    fn the_cursor_is_in_the_line_that_you_type() {
        let rows = || vec![row(vec![span(0, 1, "%")]), row(vec![span(0, 2, "字")])];
        let at = |row, column| reading(rows(), Some(Cell { column, row })).selected;
        assert_eq!(at(0, 2), Some((place(0, 2), place(0, 2))));
        assert_eq!(at(1, 0), Some((place(1, 0), place(1, 0))));
        assert_eq!(at(1, 2), Some((place(1, 1), place(1, 1))));
        assert_eq!(reading(rows(), None).selected, None);
    }

    #[test]
    fn selected_text_wins_over_the_cursor() {
        let mut first = row(vec![span(0, 5, "hello")]);
        first.selected = Some(2..5);
        let mut last = row(vec![span(0, 5, "world")]);
        last.selected = Some(0..3);
        let read = reading(vec![first, last], Some(Cell { column: 0, row: 0 }));
        assert_eq!(read.selected, Some((place(0, 2), place(1, 3))));
    }
}
