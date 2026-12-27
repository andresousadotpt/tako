use std::hint::black_box;
use std::time::Instant;
use std::{env, fs};

use tako_testkit::sample;

const RUNS: usize = 10;
const OUTPUT_BYTES: usize = 16 * 1024;
const STORE_VALUES: usize = 20;

fn main() {
    let known_values = store_values();
    let output = match env::args().nth(1) {
        Some(file) => fs::read_to_string(file).expect("the file must be readable"),
        None => tool_call_output(&known_values),
    };
    tako_redact::redact(&output, &known_values);
    for _ in 0..RUNS {
        let started = Instant::now();
        black_box(tako_redact::redact(black_box(&output), &known_values));
        println!("{:.3}", started.elapsed().as_secs_f64() * 1000.0);
    }
}

fn store_values() -> Vec<String> {
    (0..STORE_VALUES)
        .map(|index| format!("{}{index}", sample::password()))
        .collect()
}

fn tool_call_output(known_values: &[String]) -> String {
    let secrets = [
        sample::github_token(),
        sample::aws_access_key_id(),
        sample::slack_bot_token(),
        known_values[0].clone(),
    ];
    let mut output = String::with_capacity(OUTPUT_BYTES);
    let mut line = 0;
    while output.len() < OUTPUT_BYTES {
        line += 1;
        let secret = &secrets[line % secrets.len()];
        let text = match line % 8 {
            0 => format!("export API_TOKEN={secret}\n"),
            1 => format!("   Compiling crate-{line} v0.1.{line} (/repo/crates/part-{line})\n"),
            2 => format!("test sync::client::tests::case_{line} ... ok\n"),
            _ => format!("src/sync/client.rs:{line}: fetched {line} rows in {line} ms\n"),
        };
        output.push_str(&text);
    }
    output.truncate(OUTPUT_BYTES);
    output
}
