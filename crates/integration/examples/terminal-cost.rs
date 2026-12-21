#[cfg(all(target_os = "macos", debug_assertions))]
fn main() {
    measure::run();
}

#[cfg(not(all(target_os = "macos", debug_assertions)))]
fn main() {
    println!("This needs macOS and debug assertions for takod and tako-integration.");
}

#[cfg(all(target_os = "macos", debug_assertions))]
mod measure {
    use std::fs;
    use std::io::{self, Read};
    use std::time::{Duration, Instant};

    use tako_integration::terminals::{SIZE, TerminalSetup, footprint, wait_until};
    use tako_protocol::terminal::{GridSize, Terminal};
    use tako_terminal::{GhosttyCore, TerminalCore};

    const TERMINALS: usize = 10;
    const ATTACHES: usize = 30;
    const FLOOD_BYTES: u64 = 256 * 1024 * 1024;
    const AFTER_COMPRESS: Duration = Duration::from_secs(7);
    const SCREEN: GridSize = GridSize {
        columns: 120,
        rows: 40,
        ..SIZE
    };
    const LOG: &str = r#"awk 'BEGIN { for (i = 1; i <= 10000; i++) printf "%05d %s\n", i, "GET /api/repos/42/files 200 in 12 ms, 3 rows from the cache, 1 from the disk, and 0 errors" }'"#;
    const WAIT_FOR_GO: &str = "until [ -e go ]; do sleep 0.02; done;";

    pub fn run() {
        memory("idle", "echo ready");
        memory("10,000-line log", LOG);
        attach("idle", "echo ready");
        attach("10,000-line log", LOG);
        flood();
        stuck_app();
    }

    fn memory(name: &str, output: &str) {
        let setup = TerminalSetup::with_shell(&format!("{output}; echo >> printed; read line"));
        let before = footprint();
        for _ in 0..TERMINALS {
            setup.open();
        }
        wait_until("the output", || {
            fs::read(setup.file("printed")).is_ok_and(|marks| marks.len() == TERMINALS)
        });
        std::thread::sleep(Duration::from_millis(500));
        let filled = per_terminal(before);
        std::thread::sleep(AFTER_COMPRESS);
        let compressed = per_terminal(before);
        println!("memory per terminal, {name}: {filled:.2} MB, {compressed:.2} MB after a pause");
    }

    fn per_terminal(before: u64) -> f64 {
        footprint().saturating_sub(before) as f64 / TERMINALS as f64 / (1024.0 * 1024.0)
    }

    fn attach(name: &str, output: &str) {
        let setup = TerminalSetup::with_shell(&format!("{output}; echo > printed; read line"));
        let terminal = setup.open();
        wait_until("the output", || setup.file("printed").exists());
        let mut result = Vec::new();
        let mut ready = Vec::new();
        let mut restored = Vec::new();
        for _ in 0..ATTACHES {
            let app = setup.new_app();
            app.list_terminals(&setup.session).unwrap();
            let started = Instant::now();
            let channel = app.attach_terminal(&terminal.terminal, SCREEN).unwrap();
            result.push(milliseconds(started));
            let snapshot_bytes = channel.snapshot_bytes();
            let (output, _keys) = channel.split().unwrap();
            let mut snapshot = output.take(snapshot_bytes);
            let core = GhosttyCore::restore(&mut snapshot, &mut |_| {
                ready.push(milliseconds(started));
            });
            core.unwrap();
            restored.push(milliseconds(started));
        }
        println!(
            "attach, {name}: result {}, screen {}, all {} ms (median, slowest)",
            summary(result),
            summary(ready),
            summary(restored)
        );
    }

    fn flood() {
        let (setup, terminal) = setup_with_flood();
        let (mut output, _keys) = channel(&setup, &terminal);
        fs::write(setup.file("go"), "").unwrap();
        let started = Instant::now();
        let read = io::copy(&mut output.by_ref().take(FLOOD_BYTES), &mut io::sink()).unwrap();
        let seconds = started.elapsed().as_secs_f64();
        let speed = read as f64 / (1024.0 * 1024.0) / seconds;
        println!("output to a reading app: {speed:.0} MB per second");
    }

    fn stuck_app() {
        let (setup, terminal) = setup_with_flood();
        let _channel = channel(&setup, &terminal);
        let before = footprint();
        fs::write(setup.file("go"), "").unwrap();
        let started = Instant::now();
        let mut most = 0;
        let mut status = Vec::new();
        while !setup.file("printed").exists() {
            let asked = Instant::now();
            setup.app.status().unwrap();
            status.push(milliseconds(asked));
            most = most.max(footprint().saturating_sub(before));
            std::thread::sleep(Duration::from_millis(5));
        }
        println!(
            "stuck app: takod.status {} ms (median, slowest), {} MB more at most, the shell was done after {:.1} s",
            summary(status),
            most / (1024 * 1024),
            started.elapsed().as_secs_f64()
        );
    }

    fn setup_with_flood() -> (TerminalSetup, Terminal) {
        let script = format!(
            "{WAIT_FOR_GO} yes 'a line of a very long log' | head -c {FLOOD_BYTES}; echo > printed; read line"
        );
        let setup = TerminalSetup::with_shell(&script);
        let terminal = setup.open();
        (setup, terminal)
    }

    fn channel(setup: &TerminalSetup, terminal: &Terminal) -> (impl Read, impl Sized) {
        let app = setup.new_app();
        let channel = app.attach_terminal(&terminal.terminal, SCREEN).unwrap();
        let snapshot_bytes = channel.snapshot_bytes();
        let (mut output, keys) = channel.split().unwrap();
        io::copy(&mut output.by_ref().take(snapshot_bytes), &mut io::sink()).unwrap();
        (output, keys)
    }

    fn milliseconds(started: Instant) -> f64 {
        started.elapsed().as_secs_f64() * 1000.0
    }

    fn summary(mut times: Vec<f64>) -> String {
        times.sort_by(f64::total_cmp);
        let middle = times[times.len() / 2];
        format!("{middle:.2}, {:.2}", times[times.len() - 1])
    }
}
