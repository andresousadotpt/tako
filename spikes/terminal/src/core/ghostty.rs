use anyhow::Result;
use ghostty_vt::render::{CellIteration, CellIterator, Dirty, RowIterator, Snapshot};
use ghostty_vt::screen::CellWide;
use ghostty_vt::style::{RgbColor, Underline};
use ghostty_vt::terminal::CompressionMode;
use ghostty_vt::{Event, RenderState, Terminal, TerminalOptions};

use super::{SCROLLBACK_LINES, TerminalCore};
use crate::screen::{GridSize, Look, Position, Rgb, RowBuilder, Screen, Span};

pub struct GhosttyCore {
    terminal: Terminal,
    render_state: RenderState,
    rows: RowIterator,
    cells: CellIterator,
}

impl GhosttyCore {
    pub fn new(size: GridSize) -> Result<Self> {
        let mut terminal = Terminal::new(TerminalOptions {
            cols: size.columns,
            rows: size.rows,
            ..TerminalOptions::default()
        })?;
        terminal.set_scrollback_max_bytes(None)?;
        terminal.set_scrollback_max_lines(Some(SCROLLBACK_LINES))?;
        Ok(Self {
            terminal,
            render_state: RenderState::new()?,
            rows: RowIterator::new()?,
            cells: CellIterator::new()?,
        })
    }

    fn try_refresh(&mut self, screen: &mut Screen) -> Result<()> {
        let snapshot = self.render_state.update(&self.terminal)?;
        screen.cursor = visible_cursor(&snapshot)?;
        let dirty = snapshot.dirty()?;
        if dirty == Dirty::Clean {
            return Ok(());
        }
        let mut rows = self.rows.update(&snapshot)?;
        let mut index = 0;
        while let Some(row) = rows.next() {
            if dirty == Dirty::Full || row.dirty()? {
                screen.rows[index] = read_row(self.cells.update(row)?)?;
            }
            index += 1;
        }
        snapshot.clean()?;
        Ok(())
    }
}

impl TerminalCore for GhosttyCore {
    fn feed(&mut self, bytes: &[u8]) {
        self.terminal.vt_write(bytes);
    }

    fn refresh(&mut self, screen: &mut Screen) {
        self.try_refresh(screen)
            .expect("can't read the ghostty screen");
    }

    fn take_replies(&mut self) -> Vec<u8> {
        self.terminal
            .events()
            .filter_map(|event| match event {
                Event::PtyWrite(bytes) => Some(bytes),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn scrollback_lines(&self) -> usize {
        self.terminal
            .scrollback_rows()
            .expect("can't count the ghostty scrollback")
    }

    fn compress_scrollback(&mut self) -> bool {
        self.terminal.compress(CompressionMode::Full).is_ok()
    }
}

fn visible_cursor(snapshot: &Snapshot<'_>) -> Result<Option<Position>> {
    let cursor = snapshot.cursor()?;
    Ok(cursor
        .viewport
        .filter(|_| cursor.visible)
        .map(|viewport| Position {
            row: usize::from(viewport.y),
            column: usize::from(viewport.x),
        }))
}

fn read_row(mut cells: CellIteration<'_>) -> Result<Vec<Span>> {
    let mut row = RowBuilder::default();
    let mut text = String::new();
    let mut column = 0;
    while let Some(cell) = cells.next() {
        let columns = match cell.raw_cell()?.wide()? {
            CellWide::Wide => 2,
            CellWide::Narrow => 1,
            CellWide::SpacerTail | CellWide::SpacerHead => 0,
        };
        if columns > 0 {
            text.clear();
            cell.graphemes_utf8(&mut text)?;
            if text.is_empty() {
                text.push(' ');
            }
            row.push(column, columns, &text, read_look(cell)?);
        }
        column += 1;
    }
    Ok(row.finish())
}

fn read_look(cell: &CellIteration<'_>) -> Result<Look> {
    let background = cell.bg_color()?.map(rgb);
    if !cell.has_styling()? {
        return Ok(Look {
            background,
            ..Look::default()
        });
    }
    let style = cell.style()?;
    let look = Look {
        foreground: cell.fg_color()?.map(rgb),
        background,
        bold: style.bold,
        italic: style.italic,
        faint: style.faint,
        underline: style.underline != Underline::None,
        strikethrough: style.strikethrough,
    };
    Ok(if style.inverse { look.inverted() } else { look })
}

fn rgb(color: RgbColor) -> Rgb {
    Rgb {
        red: color.r,
        green: color.g,
        blue: color.b,
    }
}
