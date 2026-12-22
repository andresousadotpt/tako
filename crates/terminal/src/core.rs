use std::fmt;
use std::io::Read;
use std::ops::Range;

use crate::input::Input;
use crate::screen::Screen;
use crate::{GridSize, TerminalColors};

pub trait TerminalCore: Sized {
    fn new(size: GridSize) -> Result<Self, CoreFailed>;
    fn feed(&mut self, output: &[u8]) -> Vec<Request>;
    fn resize(&mut self, size: GridSize) -> Vec<Request>;
    fn set_colors(&mut self, colors: &TerminalColors) -> Vec<Request>;
    fn is_mid_drawing(&self) -> bool;
    fn read_changed_rows(&mut self, screen: &mut Screen);
    fn scroll(&mut self, by: Scroll);
    fn encode(&mut self, input: Input) -> Result<Vec<u8>, UnsafePaste>;
    fn select(&mut self, step: SelectStep) -> Option<String>;
    fn link_at(&self, cell: Cell) -> Option<Link>;
    fn snapshot(&mut self) -> Result<Vec<u8>, SnapshotError>;
    fn restore(
        snapshot: &mut dyn Read,
        screen_ready: &mut dyn FnMut(Screen),
    ) -> Result<Self, BadSnapshot>;
    fn clear(&mut self) -> Option<Vec<u8>>;
    fn compress(&mut self);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Answer(Vec<u8>),
    Title(String),
    CopyToClipboard(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scroll {
    Lines(isize),
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub column: u16,
    pub row: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub address: String,
    pub opens: bool,
    pub cells: Vec<LinkCells>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkCells {
    pub row: u16,
    pub columns: Range<u16>,
}

impl Link {
    pub fn covers(&self, cell: Cell) -> bool {
        self.cells
            .iter()
            .any(|cells| cells.row == cell.row && cells.columns.contains(&cell.column))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectBy {
    Cell,
    Word,
    Line,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SelectStep {
    Start {
        cell: Cell,
        into_cell: f64,
        by: SelectBy,
    },
    Extend {
        cell: Cell,
        into_cell: f64,
    },
    Copy,
    Clear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreFailed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsafePaste;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadSnapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotError {
    UnfinishedSequence,
    Failed,
}

impl fmt::Display for CoreFailed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("can't create the terminal's state")
    }
}

impl fmt::Display for UnsafePaste {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("this paste can run a command")
    }
}

impl fmt::Display for BadSnapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("can't read the terminal snapshot")
    }
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            SnapshotError::UnfinishedSequence => "a long sequence isn't finished",
            SnapshotError::Failed => "can't write the terminal snapshot",
        })
    }
}

impl std::error::Error for CoreFailed {}
impl std::error::Error for UnsafePaste {}
impl std::error::Error for BadSnapshot {}
impl std::error::Error for SnapshotError {}
