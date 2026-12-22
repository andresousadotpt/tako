use std::ops::Range;

use gpui::{App, Bounds, Hsla, Pixels, Point, ShapedLine, TextRun, Window, fill, point, px, size};
use gpui_component::ActiveTheme;
use tako_terminal::{Look, columns_of};

use crate::parts::terminal::{CURSOR_HEIGHT, LINE_CURSOR, ROW_HEIGHT, paint_line, styled_font};
use crate::theme::type_scale::TextRole;
use crate::theme::{TakoTheme, hsla};

const AFTER_THE_TEXT: f32 = 2.;
const UNDERLINE: f32 = 1.5;

#[derive(Debug, PartialEq, Eq)]
struct ComposedCell {
    bytes: Range<usize>,
    column: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ComposedCells {
    cells: Vec<ComposedCell>,
    columns: usize,
    hidden: usize,
    starts_at: usize,
}

struct ShapedCell {
    column: u16,
    line: ShapedLine,
}

pub struct ComposedText {
    cells: ComposedCells,
    shaped: Vec<ShapedCell>,
    length: usize,
    cell_width: Pixels,
    text: Hsla,
    background: Hsla,
}

impl ComposedCells {
    pub fn lay_out(text: &str, typing_column: u16, row_columns: u16) -> ComposedCells {
        let mut cells: Vec<ComposedCell> = Vec::new();
        let mut columns = 0;
        for (start, character) in text.char_indices() {
            let end = start + character.len_utf8();
            let width = usize::from(columns_of(character));
            match cells.last_mut() {
                Some(cell) if width == 0 => cell.bytes.end = end,
                _ => {
                    cells.push(ComposedCell {
                        bytes: start..end,
                        column: columns,
                    });
                    columns += width.max(1);
                }
            }
        }
        let row_columns = usize::from(row_columns);
        ComposedCells {
            cells,
            columns,
            hidden: columns.saturating_sub(row_columns),
            starts_at: usize::from(typing_column).min(row_columns.saturating_sub(columns)),
        }
    }

    pub fn column_in_row(&self, byte: usize) -> u16 {
        let cell = self.cells.iter().find(|cell| byte < cell.bytes.end);
        self.in_row(cell.map_or(self.columns, |cell| cell.column))
    }

    fn in_row(&self, column: usize) -> u16 {
        (self.starts_at + column.saturating_sub(self.hidden)) as u16
    }

    fn shown(&self) -> impl Iterator<Item = &ComposedCell> {
        self.cells.iter().filter(|cell| cell.column >= self.hidden)
    }
}

impl ComposedText {
    pub fn shape(
        text: &str,
        cells: ComposedCells,
        cell_width: Pixels,
        window: &Window,
        cx: &App,
    ) -> ComposedText {
        let palette = cx.palette();
        let color = hsla(palette.text);
        let font = styled_font(cx.theme().mono_font_family.clone(), Look::default());
        let shape_cell = |cell: &ComposedCell| {
            let text = text[cell.bytes.clone()].to_string();
            let run = TextRun {
                len: text.len(),
                font: font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let font_size = px(TextRole::Mono.style().size);
            ShapedCell {
                column: cells.in_row(cell.column),
                line: window
                    .text_system()
                    .shape_line(text.into(), font_size, &[run], None),
            }
        };
        ComposedText {
            shaped: cells.shown().map(shape_cell).collect(),
            cells,
            length: text.len(),
            cell_width,
            text: color,
            background: hsla(palette.ice),
        }
    }

    pub fn paint(&self, row: Point<Pixels>, cursor: usize, window: &mut Window, cx: &mut App) {
        let left_of = |column: u16| self.cell_width * f32::from(column);
        let left = left_of(self.cells.column_in_row(0));
        let right = left_of(self.cells.column_in_row(self.length)) + px(AFTER_THE_TEXT);
        let cursor_left = if cursor < self.length {
            left_of(self.cells.column_in_row(cursor))
        } else {
            right + px(AFTER_THE_TEXT)
        };
        let mut paint = |left: Pixels, top: f32, width: Pixels, height: f32, color| {
            let area = Bounds::new(row + point(left, px(top)), size(width, px(height)));
            window.paint_quad(fill(area, color));
        };
        let block_top = (ROW_HEIGHT - CURSOR_HEIGHT) / 2.;
        let width = right - left;
        paint(left, block_top, width, CURSOR_HEIGHT, self.background);
        paint(left, ROW_HEIGHT - UNDERLINE, width, UNDERLINE, self.text);
        paint(
            cursor_left,
            block_top,
            px(LINE_CURSOR),
            CURSOR_HEIGHT,
            self.text,
        );
        for cell in &self.shaped {
            let place = row + point(left_of(cell.column), px(0.));
            paint_line(&cell.line, place, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str, cells: &ComposedCells) -> String {
        cells
            .shown()
            .map(|cell| &text[cell.bytes.clone()])
            .collect()
    }

    #[test]
    fn text_that_fits_stays_at_the_cursor() {
        let text = "aさe\u{301}b";
        let cells = ComposedCells::lay_out(text, 4, 20);
        assert_eq!(cells.column_in_row(0), 4);
        assert_eq!(cells.column_in_row("a".len()), 5);
        assert_eq!(cells.column_in_row("aさ".len()), 7);
        assert_eq!(cells.column_in_row("aさe\u{301}".len()), 8);
        assert_eq!(cells.column_in_row(text.len()), 9);
        assert_eq!(shown(text, &cells), text);
    }

    #[test]
    fn text_with_no_room_moves_left_until_its_end_shows() {
        let text = "さいし";
        let cells = ComposedCells::lay_out(text, 17, 20);
        assert_eq!(cells.column_in_row(0), 14);
        assert_eq!(cells.column_in_row(text.len()), 20);
        assert_eq!(shown(text, &cells), text);
    }

    #[test]
    fn text_longer_than_the_row_shows_only_its_end() {
        let text = "さいしょ";
        let cells = ComposedCells::lay_out(text, 3, 5);
        assert_eq!(shown(text, &cells), "しょ");
        assert_eq!(cells.column_in_row(0), 0);
        assert_eq!(cells.column_in_row("さ".len()), 0);
        assert_eq!(cells.column_in_row("さい".len()), 1);
        assert_eq!(cells.column_in_row(text.len()), 5);
    }

    #[test]
    fn a_mark_with_no_letter_still_gets_a_cell() {
        let cells = ComposedCells::lay_out("\u{301}", 2, 20);
        assert_eq!(cells.column_in_row("\u{301}".len()), 3);
    }
}
