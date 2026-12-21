mod core;
mod grid_view;
mod measure;
mod sample_log;
mod samples;
mod screen;
mod shell;

use std::env;

use anyhow::{Result, bail};

use crate::core::CoreKind;
use crate::screen::GridSize;

const USAGE: &str = "usage: terminal-spike <parse|memory|keys|log|interrupt|preview|window> <ghostty|alacritty> [columns] [rows]";
const DEFAULT_COLUMNS: u16 = 120;
const DEFAULT_ROWS: u16 = 40;

fn main() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [command, core, size @ ..] = arguments.as_slice() else {
        bail!(USAGE);
    };
    let kind = CoreKind::parse(core)?;
    let size = parse_size(size)?;
    println!(
        "{command}: {}, {} x {}",
        kind.name(),
        size.columns,
        size.rows
    );
    match command.as_str() {
        "parse" => measure::parse::run(kind, size),
        "memory" => measure::memory::run(kind, size),
        "window" => measure::window::run(kind, size),
        #[cfg(feature = "headless")]
        "keys" => measure::keys::run(kind, size),
        #[cfg(feature = "headless")]
        "log" => measure::log::run(kind, size),
        #[cfg(feature = "headless")]
        "interrupt" => measure::interrupt::run(kind, size),
        #[cfg(feature = "headless")]
        "preview" => measure::preview::run(kind, size),
        _ => bail!(USAGE),
    }
}

fn parse_size(arguments: &[String]) -> Result<GridSize> {
    Ok(match arguments {
        [] => GridSize {
            columns: DEFAULT_COLUMNS,
            rows: DEFAULT_ROWS,
        },
        [columns, rows] => GridSize {
            columns: columns.parse()?,
            rows: rows.parse()?,
        },
        _ => bail!(USAGE),
    })
}
