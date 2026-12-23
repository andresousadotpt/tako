use std::ffi::c_int;
use std::mem;
use std::ptr;
use std::str;

use super::from_library_color;
use super::owned::{Owned, check};
use super::sys::{self, cell_data, render_data, row_data, style_flag};
use crate::core::CoreFailed;
use crate::screen::{Cursor, CursorShape, Look, Row, RowBuilder, Screen};
use crate::{Cell, GridSize, Rgb};

const USUAL_CELL_BYTES: usize = 64;

pub(super) struct View {
    state: Owned<sys::RenderState>,
    rows: Owned<sys::RowIterator>,
    cells: Owned<sys::RowCells>,
    revision: u64,
    text: Vec<u8>,
}

enum TextRead {
    Filled(usize),
    NeedsRoom(usize),
    Failed,
}

impl View {
    pub(super) fn new() -> Result<View, CoreFailed> {
        Ok(View {
            state: Owned::create(sys::ghostty_render_state_free, |out| unsafe {
                sys::ghostty_render_state_new(ptr::null(), out)
            })?,
            rows: Owned::create(sys::ghostty_render_state_row_iterator_free, |out| unsafe {
                sys::ghostty_render_state_row_iterator_new(ptr::null(), out)
            })?,
            cells: Owned::create(sys::ghostty_render_state_row_cells_free, |out| unsafe {
                sys::ghostty_render_state_row_cells_new(ptr::null(), out)
            })?,
            revision: 0,
            text: vec![0; USUAL_CELL_BYTES],
        })
    }

    pub(super) fn read(
        &mut self,
        terminal: *mut sys::Terminal,
        size: GridSize,
        screen: &mut Screen,
    ) -> Result<(), CoreFailed> {
        check(unsafe { sys::ghostty_render_state_update(self.state.raw(), terminal) })?;
        let missed_a_change = !screen.was_read_at(self.revision);
        self.revision += 1;
        screen.fit(size);
        let cursor = self.cursor_on_screen();
        screen.types_at = cursor.as_ref().map(cell_of);
        screen.cursor = cursor
            .filter(|cursor| cursor.visible)
            .map(|cursor| self.look_of(&cursor));
        if let Some(text) = self.color(render_data::TEXT) {
            screen.text = text;
        }
        if let Some(background) = self.color(render_data::BACKGROUND) {
            screen.background = background;
        }
        let changed = self.state_value(render_data::DIRTY, render_data::ALL_CHANGED);
        let all = missed_a_change || changed == Some(render_data::ALL_CHANGED);
        if all || changed != Some(render_data::CLEAN) {
            self.read_rows(screen, all)?;
        }
        screen.revision = self.revision;
        check(unsafe { sys::ghostty_render_state_clean(self.state.raw()) })
    }

    fn read_rows(&mut self, screen: &mut Screen, all: bool) -> Result<(), CoreFailed> {
        let mut rows = self.rows.raw();
        check(unsafe {
            sys::ghostty_render_state_get(
                self.state.raw(),
                render_data::ROW_ITERATOR,
                (&raw mut rows).cast(),
            )
        })?;
        for row in &mut screen.rows {
            if !unsafe { sys::ghostty_render_state_row_iterator_next(self.rows.raw()) } {
                break;
            }
            if all || self.row_value(row_data::DIRTY, true).unwrap_or(true) {
                *row = self.read_row()?;
            }
        }
        Ok(())
    }

    fn read_row(&mut self) -> Result<Row, CoreFailed> {
        let mut cells = self.cells.raw();
        check(unsafe {
            sys::ghostty_render_state_row_get(
                self.rows.raw(),
                row_data::CELLS,
                (&raw mut cells).cast(),
            )
        })?;
        let mut builder = RowBuilder::default();
        let mut column = 0;
        while unsafe { sys::ghostty_render_state_row_cells_next(self.cells.raw()) } {
            let columns = self.cell_columns();
            if columns > 0 {
                let look = self.look();
                builder.push(column, columns, self.cell_text(), look);
            }
            column += 1;
        }
        Ok(Row {
            spans: builder.finish(),
            selected: self.selected_columns(),
            revision: self.revision,
        })
    }

    fn selected_columns(&self) -> Option<std::ops::Range<u16>> {
        let asked = sys::RowSelection {
            size: mem::size_of::<sys::RowSelection>(),
            start: 0,
            end: 0,
        };
        let selected = self.row_value(row_data::SELECTION, asked)?;
        Some(selected.start..selected.end.saturating_add(1))
    }

    fn cell_columns(&self) -> u16 {
        let raw = self.cell_value(cell_data::RAW, 0_u64).unwrap_or(0);
        let mut kind = sys::NARROW;
        unsafe { sys::ghostty_cell_get(raw, sys::CELL_WIDTH_KIND, (&raw mut kind).cast()) };
        match kind {
            sys::NARROW => 1,
            sys::WIDE => 2,
            _ => 0,
        }
    }

    fn cell_text(&mut self) -> &str {
        let mut read = self.fill_text_buffer();
        if let TextRead::NeedsRoom(bytes) = read {
            self.text.resize(bytes, 0);
            read = self.fill_text_buffer();
        }
        let text = match read {
            TextRead::Filled(bytes) => &self.text[..bytes],
            TextRead::NeedsRoom(_) | TextRead::Failed => &[],
        };
        match str::from_utf8(text) {
            Ok("") | Err(_) => " ",
            Ok(text) => text,
        }
    }

    fn fill_text_buffer(&mut self) -> TextRead {
        let mut buffer = sys::Buffer {
            ptr: self.text.as_mut_ptr(),
            capacity: self.text.len(),
            len: 0,
        };
        let code = unsafe {
            sys::ghostty_render_state_row_cells_get(
                self.cells.raw(),
                cell_data::UTF8,
                (&raw mut buffer).cast(),
            )
        };
        match code {
            sys::SUCCESS => TextRead::Filled(buffer.len),
            sys::OUT_OF_SPACE => TextRead::NeedsRoom(buffer.len),
            _ => TextRead::Failed,
        }
    }

    fn look(&self) -> Look {
        let color = |data: c_int| {
            self.cell_value(data, sys::Color::default())
                .map(from_library_color)
        };
        let background = color(cell_data::BACKGROUND);
        if self.cell_value(cell_data::HAS_STYLING, false) != Some(true) {
            return Look {
                background,
                ..Look::default()
            };
        }
        let style = self.cell_value(cell_data::STYLE, sys::Style::default());
        let flags = style.unwrap_or_default().flags;
        let has = |flag: u16| flags & flag != 0;
        Look {
            text: color(cell_data::TEXT),
            background,
            bold: has(style_flag::BOLD),
            italic: has(style_flag::ITALIC),
            faint: has(style_flag::FAINT),
            inverse: has(style_flag::INVERSE),
            hidden: has(style_flag::INVISIBLE),
            underline: has(style_flag::UNDERLINE),
            strikethrough: has(style_flag::STRIKETHROUGH),
        }
    }

    fn cursor_on_screen(&self) -> Option<sys::RenderCursor> {
        let asked = sys::RenderCursor {
            size: mem::size_of::<sys::RenderCursor>(),
            in_viewport: false,
            column: 0,
            row: 0,
            wide_tail: false,
            visible: false,
            blinking: false,
            password_input: false,
            shape: 0,
        };
        self.state_value(render_data::CURSOR, asked)
            .filter(|cursor| cursor.in_viewport)
    }

    fn look_of(&self, cursor: &sys::RenderCursor) -> Cursor {
        let Cell { column, row } = cell_of(cursor);
        Cursor {
            column,
            row,
            shape: match cursor.shape {
                sys::CURSOR_BAR => CursorShape::Bar,
                sys::CURSOR_UNDERLINE => CursorShape::Underline,
                _ => CursorShape::Block,
            },
            blinks: cursor.blinking,
            color: self.color(render_data::CURSOR_COLOR),
        }
    }

    fn color(&self, data: c_int) -> Option<Rgb> {
        self.state_value(data, sys::Color::default())
            .map(from_library_color)
    }

    fn state_value<T>(&self, data: c_int, mut out: T) -> Option<T> {
        let out_pointer = ptr::from_mut(&mut out).cast();
        let code = unsafe { sys::ghostty_render_state_get(self.state.raw(), data, out_pointer) };
        (code == sys::SUCCESS).then_some(out)
    }

    fn row_value<T>(&self, data: c_int, mut out: T) -> Option<T> {
        let out_pointer = ptr::from_mut(&mut out).cast();
        let code = unsafe { sys::ghostty_render_state_row_get(self.rows.raw(), data, out_pointer) };
        (code == sys::SUCCESS).then_some(out)
    }

    fn cell_value<T>(&self, data: c_int, mut out: T) -> Option<T> {
        let out_pointer = ptr::from_mut(&mut out).cast();
        let code =
            unsafe { sys::ghostty_render_state_row_cells_get(self.cells.raw(), data, out_pointer) };
        (code == sys::SUCCESS).then_some(out)
    }
}

fn cell_of(cursor: &sys::RenderCursor) -> Cell {
    Cell {
        column: cursor.column - u16::from(cursor.wide_tail),
        row: cursor.row,
    }
}
