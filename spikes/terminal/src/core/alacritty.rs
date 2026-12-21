use std::cell::RefCell;
use std::rc::Rc;

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::{Config, Term, TermDamage, TermMode};
use alacritty_terminal::vte::ansi::Processor;

use super::{SCROLLBACK_LINES, TerminalCore, palette};
use crate::screen::{GridSize, Look, Position, RowBuilder, Screen, Span};

const CELL_WIDTH: u16 = 8;
const CELL_HEIGHT: u16 = 18;

struct Replies {
    size: GridSize,
    bytes: Rc<RefCell<Vec<u8>>>,
}

impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        let reply = match event {
            Event::PtyWrite(text) => text,
            Event::TextAreaSizeRequest(format) => format(WindowSize {
                num_lines: self.size.rows,
                num_cols: self.size.columns,
                cell_width: CELL_WIDTH,
                cell_height: CELL_HEIGHT,
            }),
            _ => return,
        };
        self.bytes.borrow_mut().extend_from_slice(reply.as_bytes());
    }
}

struct Size(GridSize);

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.0.rows)
    }

    fn columns(&self) -> usize {
        usize::from(self.0.columns)
    }
}

pub struct AlacrittyCore {
    term: Term<Replies>,
    parser: Processor,
    replies: Rc<RefCell<Vec<u8>>>,
}

impl AlacrittyCore {
    pub fn new(size: GridSize) -> Self {
        let replies = Rc::new(RefCell::new(Vec::new()));
        let config = Config {
            scrolling_history: SCROLLBACK_LINES,
            kitty_keyboard: true,
            ..Config::default()
        };
        let listener = Replies {
            size,
            bytes: replies.clone(),
        };
        Self {
            term: Term::new(config, &Size(size), listener),
            parser: Processor::new(),
            replies,
        }
    }

    fn damaged_rows(&mut self) -> Vec<usize> {
        let all_rows = 0..self.term.screen_lines();
        let damaged = match self.term.damage() {
            TermDamage::Full => all_rows.collect(),
            TermDamage::Partial(lines) => lines.map(|line| line.line).collect(),
        };
        self.term.reset_damage();
        damaged
    }

    fn read_row(&self, row: usize) -> Vec<Span> {
        let grid = self.term.grid();
        let line = Line(row as i32 - grid.display_offset() as i32);
        let cells = &grid[line];
        let mut spans = RowBuilder::default();
        let mut text = String::new();
        for column in 0..self.term.columns() {
            let cell = &cells[Column(column)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            text.clear();
            text.push(if cell.c == '\t' { ' ' } else { cell.c });
            text.extend(cell.zerowidth().into_iter().flatten());
            let columns = if cell.flags.contains(Flags::WIDE_CHAR) {
                2
            } else {
                1
            };
            spans.push(column, columns, &text, read_look(cell, self.term.colors()));
        }
        spans.finish()
    }

    fn visible_cursor(&self) -> Option<Position> {
        let point = self.term.grid().cursor.point;
        let row = point.line.0 + self.term.grid().display_offset() as i32;
        let on_screen = (0..self.term.screen_lines() as i32).contains(&row);
        (on_screen && self.term.mode().contains(TermMode::SHOW_CURSOR)).then_some(Position {
            row: row as usize,
            column: point.column.0,
        })
    }
}

impl TerminalCore for AlacrittyCore {
    fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    fn refresh(&mut self, screen: &mut Screen) {
        for row in self.damaged_rows() {
            screen.rows[row] = self.read_row(row);
        }
        screen.cursor = self.visible_cursor();
    }

    fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut *self.replies.borrow_mut())
    }

    fn scrollback_lines(&self) -> usize {
        self.term.history_size()
    }

    fn compress_scrollback(&mut self) -> bool {
        false
    }
}

fn read_look(cell: &Cell, colors: &Colors) -> Look {
    let look = Look {
        foreground: palette::resolve(cell.fg, colors),
        background: palette::resolve(cell.bg, colors),
        bold: cell.flags.contains(Flags::BOLD),
        italic: cell.flags.contains(Flags::ITALIC),
        faint: cell.flags.contains(Flags::DIM),
        underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
        strikethrough: cell.flags.contains(Flags::STRIKEOUT),
    };
    if cell.flags.contains(Flags::INVERSE) {
        look.inverted()
    } else {
        look
    }
}
