use std::ops::Range;

use crate::{Cell, GridSize, Rgb};

const NEVER_READ: u64 = 0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Screen {
    pub columns: u16,
    pub rows: Vec<Row>,
    pub cursor: Option<Cursor>,
    pub types_at: Option<Cell>,
    pub modes: Modes,
    pub text: Rgb,
    pub background: Rgb,
    pub scroll: ScrollPosition,
    pub revision: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub spans: Vec<Span>,
    pub selected: Option<Range<u16>>,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub column: u16,
    pub columns: u16,
    pub text: String,
    pub look: Look,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    pub text: Option<Rgb>,
    pub background: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub inverse: bool,
    pub hidden: bool,
    pub underline: bool,
    pub strikethrough: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub column: u16,
    pub row: u16,
    pub shape: CursorShape,
    pub blinks: bool,
    pub color: Option<Rgb>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Bar,
    Underline,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modes {
    pub full_screen: bool,
    pub takes_mouse: bool,
    pub bracketed_paste: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScrollPosition {
    pub lines: u64,
    pub first_shown: u64,
}

impl Screen {
    pub fn is_at_end(&self) -> bool {
        self.scroll.first_shown + self.rows.len() as u64 >= self.scroll.lines
    }

    pub fn row_text(&self, row: usize) -> String {
        let mut text = String::new();
        let mut column = 0;
        for span in self.rows.get(row).map_or(&[][..], |row| &row.spans) {
            text.extend(std::iter::repeat_n(
                ' ',
                usize::from(span.column.saturating_sub(column)),
            ));
            text.push_str(&span.text);
            column = span.column + span.columns;
        }
        text
    }

    pub(crate) fn read_every_row_next_time(&mut self) {
        self.revision = NEVER_READ;
    }

    pub(crate) fn was_read_at(&self, revision: u64) -> bool {
        self.revision != NEVER_READ && self.revision == revision
    }

    pub(crate) fn fit(&mut self, size: GridSize) {
        self.columns = size.columns;
        self.rows.resize_with(usize::from(size.rows), Row::default);
    }
}

impl Look {
    fn shows_on_blanks(&self) -> bool {
        self.background.is_some() || self.inverse || self.underline || self.strikethrough
    }
}

#[derive(Default)]
pub(crate) struct RowBuilder {
    spans: Vec<Span>,
    text: String,
    column: u16,
    columns: u16,
    look: Look,
}

impl RowBuilder {
    pub(crate) fn push(&mut self, column: u16, columns: u16, text: &str, look: Look) {
        let stands_alone = columns > 1 || !text.is_ascii();
        if stands_alone || look != self.look || column != self.column + self.columns {
            self.close_span();
        }
        if self.text.is_empty() {
            self.column = column;
            self.columns = 0;
            self.look = look;
        }
        self.text.push_str(text);
        self.columns += columns;
        if stands_alone {
            self.close_span();
        }
    }

    pub(crate) fn finish(mut self) -> Vec<Span> {
        self.close_span();
        self.spans
    }

    fn close_span(&mut self) {
        let mut text = std::mem::take(&mut self.text);
        if !self.look.shows_on_blanks() {
            let kept = text.trim_end_matches(' ').len();
            self.columns -= u16::try_from(text.len() - kept).unwrap_or(self.columns);
            text.truncate(kept);
        }
        if !text.is_empty() {
            self.spans.push(Span {
                column: self.column,
                columns: self.columns,
                text,
                look: self.look,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOLD: Look = Look {
        text: None,
        background: None,
        bold: true,
        italic: false,
        faint: false,
        inverse: false,
        hidden: false,
        underline: false,
        strikethrough: false,
    };

    fn row(cells: &[(&str, u16, Look)]) -> Vec<(u16, u16, String)> {
        let mut builder = RowBuilder::default();
        let mut column = 0;
        for (text, columns, look) in cells {
            builder.push(column, *columns, text, *look);
            column += columns;
        }
        let spans = builder.finish().into_iter();
        spans
            .map(|span| (span.column, span.columns, span.text))
            .collect()
    }

    #[test]
    fn cells_with_one_look_make_one_span() {
        let plain = Look::default();
        let spans = row(&[("a", 1, plain), ("b", 1, plain), ("c", 1, BOLD)]);
        assert_eq!(spans, [(0, 2, "ab".to_string()), (2, 1, "c".to_string())]);
    }

    #[test]
    fn a_wide_character_stands_alone() {
        let plain = Look::default();
        let spans = row(&[("a", 1, plain), ("字", 2, plain), ("b", 1, plain)]);
        assert_eq!(
            spans,
            [
                (0, 1, "a".to_string()),
                (1, 2, "字".to_string()),
                (3, 1, "b".to_string())
            ]
        );
    }

    #[test]
    fn blanks_at_the_end_stay_only_when_they_show() {
        let plain = Look::default();
        let inverse = Look {
            inverse: true,
            ..plain
        };
        assert_eq!(
            row(&[("a", 1, plain), (" ", 1, plain)]),
            [(0, 1, "a".to_string())]
        );
        assert_eq!(
            row(&[("a", 1, inverse), (" ", 1, inverse)]),
            [(0, 2, "a ".to_string())]
        );
    }
}
