use std::mem::MaybeUninit;
use std::process;

use anyhow::{Result, ensure};

use crate::core::{CoreKind, SCROLLBACK_LINES};
use crate::sample_log::LogKind;
use crate::screen::{GridSize, Screen};

const TERMINALS: usize = 10;

pub fn run(kind: CoreKind, size: GridSize) -> Result<()> {
    let log = LogKind::Colored.lines(2 * SCROLLBACK_LINES);
    let before = footprint()?;
    let mut terminals = Vec::new();
    for _ in 0..TERMINALS {
        let mut core = kind.create(size)?;
        let mut screen = Screen::new(size);
        core.feed(&log);
        core.refresh(&mut screen);
        terminals.push((core, screen));
    }
    let after = footprint()?;
    println!("  scrollback: {} lines", terminals[0].0.scrollback_lines());
    println!("  per terminal: {:.1} MB", per_terminal(before, after));
    if terminals
        .iter_mut()
        .all(|(core, _)| core.compress_scrollback())
    {
        let compressed = footprint()?;
        println!(
            "  per terminal, compressed: {:.1} MB",
            per_terminal(before, compressed)
        );
    }
    Ok(())
}

fn per_terminal(before: u64, after: u64) -> f64 {
    after.saturating_sub(before) as f64 / 1e6 / TERMINALS as f64
}

fn footprint() -> Result<u64> {
    let mut usage = MaybeUninit::<libc::rusage_info_v4>::zeroed();
    let status = unsafe {
        libc::proc_pid_rusage(
            process::id() as libc::c_int,
            libc::RUSAGE_INFO_V4,
            usage.as_mut_ptr().cast(),
        )
    };
    ensure!(status == 0, "can't read the memory use");
    Ok(unsafe { usage.assume_init() }.ri_phys_footprint)
}
