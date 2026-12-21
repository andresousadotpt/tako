use std::time::Instant;

use anyhow::Result;

use crate::core::CoreKind;
use crate::sample_log::LogKind;
use crate::samples::Samples;
use crate::screen::GridSize;

const LOG_BYTES: usize = 32 * 1024 * 1024;
const CHUNK_BYTES: usize = 64 * 1024;
const RUNS: usize = 20;

pub fn run(kind: CoreKind, size: GridSize) -> Result<()> {
    for log_kind in LogKind::ALL {
        let log = log_kind.bytes(LOG_BYTES);
        let mut speeds = Samples::default();
        for _ in 0..RUNS {
            let mut core = kind.create(size)?;
            let started = Instant::now();
            for chunk in log.chunks(CHUNK_BYTES) {
                core.feed(chunk);
            }
            speeds.add(log.len() as f64 / 1e6 / started.elapsed().as_secs_f64());
        }
        println!(
            "  {} log: median {:.0} MB/s, slowest {:.0} MB/s, n {RUNS}",
            log_kind.name(),
            speeds.median(),
            speeds.lowest()
        );
    }
    Ok(())
}
