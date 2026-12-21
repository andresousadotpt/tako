use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Result, ensure};

use super::headless::HeadlessTerminal;
use crate::core::CoreKind;
use crate::sample_log::LogKind;
use crate::samples::Samples;
use crate::screen::GridSize;

const LOG_BYTES: usize = 64 * 1024 * 1024;
const FRAME: Duration = Duration::from_nanos(8_333_333);
const DRAW_ALLOWANCE: Duration = Duration::from_millis(4);
const LONGEST_RUN: Duration = Duration::from_secs(60);
const END: &str = "END-OF-LOG";

pub fn run(kind: CoreKind, size: GridSize) -> Result<()> {
    for log_kind in LogKind::ALL {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/sample.log");
        let log = log_kind.bytes(LOG_BYTES);
        fs::write(&path, &log)?;
        let mut terminal = HeadlessTerminal::start(kind, size)?;
        terminal.send(&format!("cat target/sample.log; echo {END}\r"));
        let mut frames = Samples::default();
        let mut received = 0;
        let started = Instant::now();
        while !shows_end(&terminal) {
            ensure!(started.elapsed() < LONGEST_RUN, "the log never ended");
            received += feed_until(&mut terminal, Instant::now() + FRAME - DRAW_ALLOWANCE);
            let drawing = Instant::now();
            terminal.refresh();
            terminal.draw()?;
            frames.add_time(drawing.elapsed());
        }
        let seconds = started.elapsed().as_secs_f64();
        println!(
            "  {} log: {:.0} MB/s to the screen, {:.0} frames/s",
            log_kind.name(),
            received as f64 / 1e6 / seconds,
            frames.count() as f64 / seconds
        );
        println!("    read and draw one frame: {}", frames.summary("ms"));
    }
    Ok(())
}

fn shows_end(terminal: &HeadlessTerminal) -> bool {
    let screen = terminal.screen.borrow();
    (0..screen.rows.len()).any(|row| screen.row_text(row) == END)
}

fn feed_until(terminal: &mut HeadlessTerminal, deadline: Instant) -> usize {
    let mut received = 0;
    while let Some(chunk) = terminal.next_chunk(deadline.saturating_duration_since(Instant::now()))
    {
        terminal.feed(&chunk);
        received += chunk.len();
    }
    received
}
