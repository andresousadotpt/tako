use std::hint::black_box;
use std::time::Instant;

const RUNS: usize = 10;
const REPOS: usize = 128;
const SESSIONS: usize = 700;
const ACTIONS_AND_PAGES: usize = 172;
const FILES_PER_REPO: usize = 2_000;
const ROWS_SHOWN: usize = 5;
const FILES_SHOWN: usize = 10;
const ROW_QUERIES: [&str; 5] = ["a", "sycl", "login", "flaky login", "zzzz"];
const PATH_QUERIES: [&str; 5] = ["s", "sycl", "client.ts", "src sync test", "zzzz"];
const TOPICS: [&str; 8] = [
    "sync", "login", "billing", "search", "editor", "client", "report", "upload",
];
const TASKS: [&str; 5] = ["Fix flaky", "Add", "Speed up", "Explain", "Clean up the"];

fn main() {
    measure("rows", &palette_rows(), &ROW_QUERIES, ROWS_SHOWN);
    measure("paths", &file_paths(), &PATH_QUERIES, FILES_SHOWN);
}

fn measure(name: &str, items: &[String], queries: &[&str], limit: usize) {
    slowest_query_ms(items, queries, limit);
    for _ in 0..RUNS {
        println!("{name} {:.3}", slowest_query_ms(items, queries, limit));
    }
}

fn slowest_query_ms(items: &[String], queries: &[&str], limit: usize) -> f64 {
    queries
        .iter()
        .map(|query| {
            let started = Instant::now();
            black_box(tako_search::rank(black_box(query), items, limit));
            started.elapsed().as_secs_f64() * 1000.0
        })
        .fold(0.0, f64::max)
}

fn palette_rows() -> Vec<String> {
    let repos = (0..REPOS).map(repo);
    let sessions = (0..SESSIONS).map(|index| {
        let task = TASKS[index % TASKS.len()];
        format!("{task} {} test {index}", topic(index))
    });
    let actions = (0..ACTIONS_AND_PAGES).map(|index| format!("Go to {} {index}", topic(index)));
    repos.chain(sessions).chain(actions).collect()
}

fn file_paths() -> Vec<String> {
    (0..REPOS)
        .flat_map(|index| (0..FILES_PER_REPO).map(move |file| file_path(index, file)))
        .collect()
}

fn file_path(repo_index: usize, file: usize) -> String {
    let folder = topic(file);
    let name = topic(file / TOPICS.len() + repo_index);
    let ending = if file.is_multiple_of(3) {
        "test.ts"
    } else {
        "ts"
    };
    format!("packages/{folder}-{repo_index}/src/{name}/{name}-{file}.{ending}")
}

fn repo(index: usize) -> String {
    format!("github.com/acme/{}-{index}", topic(index))
}

fn topic(index: usize) -> &'static str {
    TOPICS[index % TOPICS.len()]
}
