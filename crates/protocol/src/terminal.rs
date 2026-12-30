use std::ops::RangeInclusive;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::arm::ArmId;
use crate::client::{CallError, Client};
use crate::error::RpcError;
use crate::types::{Empty, SessionId, TerminalId};
use crate::{code, method};

mod channel;
mod color;

pub use channel::{TerminalChannel, TerminalOutput};
pub use color::{NotAColor, Rgb, TerminalColors};

pub const SNAPSHOT_VERSION: &str = "libghostty-vt 1.1.0";
pub const MAX_TERMINALS: usize = 50;
const USABLE_CELLS: RangeInclusive<u16> = 1..=2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppCheckStartParams {
    pub method: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppCheckCode {
    pub code: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridSize {
    pub columns: u16,
    pub rows: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl GridSize {
    pub fn is_usable(&self) -> bool {
        USABLE_CELLS.contains(&self.columns) && USABLE_CELLS.contains(&self.rows)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Terminal {
    pub terminal: TerminalId,
    pub session: SessionId,
    pub folder: PathBuf,
    pub arm: Option<ArmId>,
    pub title: String,
    pub program: Option<String>,
    pub exit: Option<TerminalExit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalExit {
    Code(i32),
    Signal(i32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TerminalStart {
    Shell { folder: PathBuf },
    Arm { arm: ArmId },
    SignIn { agent: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalOpenParams {
    pub session: SessionId,
    pub size: GridSize,
    pub start: TerminalStart,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalListParams {
    pub session: SessionId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalListResult {
    pub terminals: Vec<Terminal>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalAttachParams {
    pub terminal: TerminalId,
    pub size: GridSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalAttachResult {
    pub snapshot_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalResizeParams {
    pub terminal: TerminalId,
    pub size: GridSize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalParams {
    pub terminal: TerminalId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalChanged {
    pub session: SessionId,
    pub terminals: Vec<Terminal>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalExited {
    pub terminal: TerminalId,
    pub exit: TerminalExit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CantStartShellData {
    pub command: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalsRunningData {
    pub terminals: Vec<Terminal>,
    pub changes_committed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TooManyTerminalsData {
    pub limit: usize,
}

impl RpcError {
    pub fn only_the_app() -> RpcError {
        RpcError::new(code::ONLY_THE_APP, "Only the tako app can do this.")
    }

    pub fn only_the_development_app() -> RpcError {
        let message = "Only the tako app can do this. In a development build, start takod with `make run-takod` and the app with `make run-app`.";
        RpcError::new(code::ONLY_THE_APP, message)
    }

    pub fn system_protection_is_off() -> RpcError {
        let message = "Terminals need System Integrity Protection, and it's off on this Mac.";
        RpcError::new(code::ONLY_THE_APP, message)
    }

    pub fn cant_start_shell(data: CantStartShellData) -> RpcError {
        let message = format!("Can't start {}: {}.", data.command.display(), data.reason);
        RpcError::new(code::CANT_START_SHELL, message).with_data(data)
    }

    pub fn terminals_running(data: TerminalsRunningData) -> RpcError {
        let message = "This session has terminals that still run.";
        RpcError::new(code::TERMINALS_RUNNING, message).with_data(data)
    }

    pub fn too_many_terminals(limit: usize) -> RpcError {
        let message =
            format!("{limit} terminals are open, the most tako can run. Close one first.");
        RpcError::new(code::TOO_MANY_TERMINALS, message).with_data(TooManyTerminalsData { limit })
    }
}

impl Client {
    pub fn open_terminal(&self, params: &TerminalOpenParams) -> Result<Terminal, CallError> {
        self.call_as_app(method::TERMINAL_OPEN, params)
    }

    pub fn list_terminals(&self, session: &SessionId) -> Result<TerminalListResult, CallError> {
        let params = TerminalListParams {
            session: session.clone(),
        };
        self.call_as_app(method::TERMINAL_LIST, &params)
    }

    pub fn resize_terminal(
        &self,
        terminal: &TerminalId,
        size: GridSize,
    ) -> Result<Empty, CallError> {
        let params = TerminalResizeParams {
            terminal: terminal.clone(),
            size,
        };
        self.call_as_app(method::TERMINAL_RESIZE, &params)
    }

    pub fn set_terminal_colors(&self, colors: &TerminalColors) -> Result<Empty, CallError> {
        self.call_as_app(method::TERMINAL_SET_COLORS, colors)
    }

    pub fn clear_terminal(&self, terminal: &TerminalId) -> Result<Empty, CallError> {
        self.call_as_app(method::TERMINAL_CLEAR, &only(terminal))
    }

    pub fn close_terminal(&self, terminal: &TerminalId) -> Result<Empty, CallError> {
        self.call_as_app(method::TERMINAL_CLOSE, &only(terminal))
    }
}

fn only(terminal: &TerminalId) -> TerminalParams {
    TerminalParams {
        terminal: terminal.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_needs_at_least_one_cell_and_has_a_limit() {
        let size = |columns, rows| GridSize {
            columns,
            rows,
            cell_width: 8,
            cell_height: 16,
        };
        assert!(size(1, 1).is_usable() && size(2000, 2000).is_usable());
        for unusable in [size(0, 24), size(80, 0), size(2001, 24), size(80, u16::MAX)] {
            assert!(!unusable.is_usable(), "{unusable:?}");
        }
    }
}
