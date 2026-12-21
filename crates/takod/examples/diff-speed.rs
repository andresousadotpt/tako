use std::hint::black_box;
use std::time::Instant;

use takod::diff::{Version, compare};

const RUNS: usize = 10;
const LINES: usize = 10_000;
const LINES_PER_CHANGE: usize = 20;

fn main() {
    let old: String = (0..LINES).map(line).collect();
    let new: String = (0..LINES).map(line_after_the_change).collect();
    for run in 0..=RUNS {
        let started = Instant::now();
        black_box(compare(version(black_box(&old)), version(black_box(&new))));
        if run > 0 {
            println!("{:.3}", started.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

fn version(text: &str) -> Option<Version<'_>> {
    Some(Version {
        path: "src/sync/client.ts",
        mode: "100644",
        text,
    })
}

fn line(number: usize) -> String {
    match number % 5 {
        0 => format!("async function retry{number}(request: Request) {{\n"),
        1 => format!("    const limit = attempts + {number};\n"),
        2 => format!("    await send(request, {{ timeout: {number} }});\n"),
        3 => "}\n".to_string(),
        _ => "\n".to_string(),
    }
}

fn line_after_the_change(number: usize) -> String {
    let line = line(number);
    match number % (3 * LINES_PER_CHANGE) {
        1 => line.replace("attempts", "maxAttempts"),
        21 => String::new(),
        41 => format!("{line}    log.debug(\"attempt {number}\");\n"),
        _ => line,
    }
}
