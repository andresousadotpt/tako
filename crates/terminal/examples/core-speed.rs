use std::hint::black_box;
use std::time::Instant;

use tako_terminal::{CoreFailed, GhosttyCore, GridSize, Screen, TerminalCore};

const RUNS: usize = 30;
const LINES: usize = 10_000;
const CHUNK: usize = 64 * 1024;
const SIZES: [(u16, u16); 2] = [(120, 40), (200, 60)];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for (columns, rows) in SIZES {
        let size = GridSize {
            columns,
            rows,
            cell_width: 8,
            cell_height: 16,
        };
        for (name, log) in [("plain", plain_log()), ("colored", colored_log())] {
            println!("{columns}x{rows} {name}, {} KB of output", log.len() / 1024);
            measure(size, &log)?;
        }
    }
    Ok(())
}

fn measure(size: GridSize, log: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let snapshot = filled_core(size, log)?.snapshot()?;
    println!("  snapshot KB {}", snapshot.len() / 1024);
    report("feed ms", || {
        let started = Instant::now();
        black_box(filled_core(size, log))?;
        Ok(milliseconds(started))
    })?;
    report("snapshot ms", || {
        let mut core = filled_core(size, log)?;
        let started = Instant::now();
        black_box(core.snapshot())?;
        Ok(milliseconds(started))
    })?;
    report("screen ready ms", || {
        let mut ready = 0.0;
        let started = Instant::now();
        GhosttyCore::restore(&mut &snapshot[..], &mut |screen| {
            black_box(screen);
            ready = milliseconds(started);
        })?;
        Ok(ready)
    })?;
    report("restore ms", || {
        let started = Instant::now();
        black_box(GhosttyCore::restore(&mut &snapshot[..], &mut |_| {}))?;
        Ok(milliseconds(started))
    })?;
    report("compress ms", || {
        let mut core = filled_core(size, log)?;
        let started = Instant::now();
        core.compress();
        Ok(milliseconds(started))
    })?;
    report("read one changed row ms", || {
        let mut core = filled_core(size, log)?;
        let mut screen = Screen::default();
        core.read_changed_rows(&mut screen);
        core.feed(b"a");
        let started = Instant::now();
        core.read_changed_rows(black_box(&mut screen));
        Ok(milliseconds(started))
    })
}

fn report(
    name: &str,
    mut run: impl FnMut() -> Result<f64, Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut times = (0..RUNS).map(|_| run()).collect::<Result<Vec<_>, _>>()?;
    times.sort_by(f64::total_cmp);
    println!("  {name} {:.3}", times[RUNS / 2]);
    Ok(())
}

fn milliseconds(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

fn filled_core(size: GridSize, log: &[u8]) -> Result<GhosttyCore, CoreFailed> {
    let mut core = GhosttyCore::new(size)?;
    for chunk in log.chunks(CHUNK) {
        core.feed(chunk);
    }
    Ok(core)
}

fn plain_log() -> Vec<u8> {
    (0..LINES)
        .flat_map(|line| {
            format!(
                "{line:>6} GET /api/items/{line} 200 in {} ms, {:0>60}\r\n",
                line % 90,
                line
            )
            .into_bytes()
        })
        .collect()
}

fn colored_log() -> Vec<u8> {
    (0..LINES)
        .flat_map(|line| {
            let color = line % 256;
            format!(
                "\x1b[2m{line:>6}\x1b[0m \x1b[1;38;5;{color}mGET\x1b[0m /api/items/{line} \x1b[32m200\x1b[0m in \x1b[33m{} ms\x1b[0m, {line:0>60}\r\n",
                line % 90
            )
            .into_bytes()
        })
        .collect()
}
