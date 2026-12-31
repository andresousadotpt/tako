use std::path::Path;
use std::time::{Duration, Instant};
use std::{fs, thread};

use tako_protocol::index::RootState;
use tako_protocol::learner::Area;
use tako_protocol::note::{NoteListParams, WrittenBy};
use tako_protocol::storage::RepoId;
use takod::{Concepts, Index, IndexSetup};

const RUNS: usize = 10;
const NOTES: usize = 10_000;
const NOTE_BYTES: usize = 2_000;
const NOTES_PER_RARE_WORD: usize = 2_500;
const MOST_WAIT: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(20);
const TIMES: usize = 1_103_515_245;
const PLUS: usize = 12_345;
const WORDS: [&str; 16] = [
    "retry", "token", "branch", "queue", "worker", "cache", "schema", "deploy", "timeout",
    "request", "session", "commit", "folder", "index", "reader", "writer",
];

fn main() {
    let home = tempfile::tempdir().expect("can't make a temp folder");
    let cache = tempfile::tempdir().expect("can't make a temp folder");
    write_notes(&home.path().join("notes"));
    let index = Index::default();
    let running = index.start(IndexSetup {
        home: home.path().to_path_buf(),
        cache: cache.path().join("tako"),
        git: "git".into(),
        progress: Box::new(|_| {}),
        notes_changed: Box::new(|| {}),
    });
    wait_until_ready(&index);
    for run in 0..=RUNS {
        let slowest = requests().iter().map(|request| time(&index, request)).max();
        if let Some(slowest) = slowest.filter(|_| run > 0) {
            println!("{:.3}", slowest.as_secs_f64() * 1000.0);
        }
    }
    drop(running);
}

fn requests() -> [NoteListParams; 5] {
    let words = |query: &str| NoteListParams {
        query: query.to_string(),
        ..NoteListParams::default()
    };
    [
        words(""),
        words("retry"),
        words("zebra"),
        words("retry token branch"),
        NoteListParams {
            by: Some(WrittenBy::You),
            area: Some(Area::Code {
                repo: repo(1),
                path: "src".to_string(),
            }),
            ..words("retry")
        },
    ]
}

fn time(index: &Index, request: &NoteListParams) -> Duration {
    let started = Instant::now();
    let list = index
        .list_notes(request, &Concepts::default())
        .expect("can't list the notes");
    let took = started.elapsed();
    assert_eq!(list.total as usize, NOTES);
    assert!(list.matches > 0, "no note matches {request:?}");
    took
}

fn wait_until_ready(index: &Index) {
    let started = Instant::now();
    let is_ready = || {
        let roots = index.status().roots;
        !roots.is_empty() && roots.iter().all(|root| root.state == RootState::Ready)
    };
    while !is_ready() {
        assert!(started.elapsed() < MOST_WAIT, "the index isn't ready");
        thread::sleep(POLL);
    }
}

fn write_notes(folder: &Path) {
    fs::create_dir_all(folder).expect("can't make the notes folder");
    for number in 0..NOTES {
        fs::write(folder.join(format!("note-{number}.md")), note(number))
            .expect("can't write a note");
    }
}

fn repo(number: usize) -> RepoId {
    RepoId(format!("github.com/example/service-{}", number % 8))
}

fn note(number: usize) -> String {
    let by = if number.is_multiple_of(3) {
        "bot"
    } else {
        "you"
    };
    let repo = repo(number).0;
    let (folder, concept) = (number % 40, number % 60);
    let mut text = format!(
        "---\nby: {by}\nat: 2026-12-28T19:04:05Z\nrepo: {repo}\ncode:\n    - src/part{folder}/file{number}.ts\nconcepts:\n    - concept {concept}\n---\n\n# Note {number}\n\n"
    );
    if number.is_multiple_of(NOTES_PER_RARE_WORD) {
        text.push_str("zebra ");
    }
    let mut place = number;
    while text.len() < NOTE_BYTES {
        place = place.wrapping_mul(TIMES).wrapping_add(PLUS);
        text.push_str(WORDS[(place >> 7) % WORDS.len()]);
        text.push(if place.is_multiple_of(11) { '\n' } else { ' ' });
    }
    text
}
