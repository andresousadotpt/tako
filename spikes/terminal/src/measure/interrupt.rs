use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

use super::headless::HeadlessTerminal;
use crate::core::CoreKind;
use crate::samples::Samples;
use crate::screen::{GridSize, Screen};
use crate::shell::PROMPT;

const ROUNDS: usize = 30;
const FLOOD: Duration = Duration::from_millis(300);
const FRAME: Duration = Duration::from_millis(8);
const LONGEST_WAIT: Duration = Duration::from_secs(10);
const COMMAND: &str =
    "clear; yes '2026-01-01T10:00:00Z INFO api::sync request GET /v1/items status=200'\r";

pub fn run(kind: CoreKind, size: GridSize) -> Result<()> {
    let mut terminal = HeadlessTerminal::start(kind, size)?;
    let mut waits = Samples::default();
    for _ in 0..ROUNDS {
        terminal.send(COMMAND);
        let flood_end = Instant::now() + FLOOD;
        while Instant::now() < flood_end {
            draw_next_frame(&mut terminal)?;
        }
        let pressed = Instant::now();
        terminal.send("\x03");
        while !shows_prompt(&terminal.screen.borrow()) {
            ensure!(pressed.elapsed() < LONGEST_WAIT, "no prompt after ctrl-c");
            draw_next_frame(&mut terminal)?;
        }
        waits.add_time(pressed.elapsed());
        terminal.settle();
    }
    println!("  ctrl-c to a drawn prompt: {}", waits.summary("ms"));
    Ok(())
}

fn draw_next_frame(terminal: &mut HeadlessTerminal) -> Result<()> {
    let deadline = Instant::now() + FRAME;
    while let Some(chunk) = terminal.next_chunk(deadline.saturating_duration_since(Instant::now()))
    {
        terminal.feed(&chunk);
    }
    terminal.refresh();
    terminal.draw()?;
    Ok(())
}

fn shows_prompt(screen: &Screen) -> bool {
    screen
        .cursor
        .is_some_and(|cursor| screen.row_text(cursor.row) == PROMPT)
}
