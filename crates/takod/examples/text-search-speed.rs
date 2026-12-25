use std::collections::HashSet;
use std::env;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tako_protocol::file::MAX_FOUND_LINES;
use tako_search::text::TextQuery;
use takod::files::text_search::{IgnoreRules, SearchedFolder, TextSearch};

const RUNS: usize = 5;

fn main() {
    let mut arguments = env::args().skip(1);
    let (Some(folder), Some(text)) = (arguments.next(), arguments.next()) else {
        eprintln!("Give a folder and the text to find.");
        return;
    };
    for _ in 0..RUNS {
        println!("{}", measure(PathBuf::from(&folder), &text));
    }
}

fn measure(folder: PathBuf, text: &str) -> String {
    let query = TextQuery {
        text: text.to_string(),
        ..TextQuery::default()
    };
    let started = Instant::now();
    let search = TextSearch {
        pattern: query.compile().expect("plain text is always a good query"),
        folders: vec![SearchedFolder {
            folder,
            repo: None,
            rules: IgnoreRules::AlsoFromAbove,
        }],
        skip: HashSet::new(),
        most: MAX_FOUND_LINES,
    };
    let mut first: Option<Duration> = None;
    let mut lines = 0;
    search.run(
        || true,
        |told| {
            let found: usize = told.files.iter().map(|file| file.matches.len()).sum();
            if found > 0 {
                first.get_or_insert(started.elapsed());
            }
            lines += found;
        },
    );
    let first = first.map_or("none".to_string(), milliseconds);
    let end = milliseconds(started.elapsed());
    format!("lines {lines}, first {first}, end {end}")
}

fn milliseconds(time: Duration) -> String {
    format!("{:.1} ms", time.as_secs_f64() * 1_000.0)
}
