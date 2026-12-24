mod address;
mod core;
mod emoji;
mod ghostty;
mod input;
mod screen;
mod text;

pub use crate::address::{Address, address_to_open, read_address};
pub use crate::core::{
    BadSnapshot, Cell, CoreFailed, Link, LinkCells, Request, Scroll, SelectBy, SelectStep,
    SnapshotError, TerminalCore, UnsafePaste,
};
pub use ghostty::{GhosttyCore, columns_of, library_version};
pub use input::{Input, Key, KeyPress, Modifiers, MouseAction, MouseButton, MouseEvent};
pub use screen::{Cursor, CursorShape, Look, Modes, Row, Screen, ScrollPosition, Span};
pub use tako_protocol::terminal::{GridSize, Rgb, TerminalColors};
pub use text::{VisibleChar, clean_name, visible, visible_chars, visible_lines};

pub const SCROLLBACK_LINES: usize = 10_000;
pub const SCROLLBACK_BYTES: usize = 32 * 1024 * 1024;
pub const UNFINISHED_SEQUENCE_BYTES: usize = 64 * 1024;
pub const CLIPBOARD_BYTES: usize = 1024 * 1024;
pub const CANCEL_SEQUENCE: &[u8] = b"\x18";
