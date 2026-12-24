#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, write};
use tako_protocol::language_server::{Hint, LineRange, RunIn};

const LONGEST_LOAD: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(250);
const SERVERS_SAY_IT_WITHIN: Duration = Duration::from_secs(2);
const KEYS: usize = 10;
const CARGO: &str = "[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const RETRY: &str = "use std::time::Duration;

const BASE: Duration = Duration::from_millis(200);
fn wait_for(attempt: u32, most: Duration) -> Duration {
    let wait = BASE * 2u32.pow(attempt);
    wait.min(most)
}
fn main() {
    let first = wait_for(1, BASE);
    drop(first);
}
";
const QUEUE: &str = "interface Batch { id: number }
declare function push(batch: Batch): Promise<void>
declare function withRetry(fn: () => Promise<void>, tries: number): Promise<void>
class Queue {
  items: Batch[] = []
  tries = 3
  async flush() {
    const batches = this.items.splice(0)
    for (const batch of batches) {
      await withRetry(() => push(batch), this.tries)
    }
  }
  isFull() {
    return this.items.length > 3
  }
}
";

struct Project {
    editor: Editor,
    file: PathBuf,
    text: &'static str,
    _repo: tempfile::TempDir,
}

fn project(files: &[(&str, &str)], file: &str, text: &'static str) -> Project {
    let repo = repo_with_readme("# example\n");
    for (path, text) in files.iter().chain([&(file, text)]) {
        write(repo.path(), path, text);
    }
    let fakes = Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    };
    let editor = Editor::open_with_your_programs(&fakes, repo.path());
    let file = repo.path().join(file);
    editor.open_text(&file);
    editor.choose(&file, RunIn::YourFolder, RunIn::Off);
    Project {
        editor,
        file,
        text,
        _repo: repo,
    }
}

impl Project {
    fn every_line(&self) -> LineRange {
        LineRange {
            first: 0,
            last: self.text.lines().count() as u32,
        }
    }

    fn hints_when_loaded(&self) -> Vec<Hint> {
        let started = Instant::now();
        loop {
            match self.editor.hints(&self.file, 1, self.every_line()) {
                Ok(found) if !found.is_empty() => return found,
                other => assert!(started.elapsed() < LONGEST_LOAD, "no hints: {other:?}"),
            }
            thread::sleep(POLL);
        }
    }

    fn with_the_hints_in_it(&self, hints: &[Hint]) -> Vec<String> {
        let mut lines: Vec<String> = self.text.lines().map(str::to_string).collect();
        for hint in hints.iter().rev() {
            lines[hint.at.line as usize].insert_str(hint.at.column as usize, &hint.text);
        }
        let lines = lines.iter().zip(self.text.lines());
        let changed = lines.filter(|(with_hints, line)| with_hints != line);
        changed.map(|(line, _)| line.trim().to_string()).collect()
    }

    fn changes_heard_after_each_key(&self) -> usize {
        self.editor.hint_changes_within(SERVERS_SAY_IT_WITHIN);
        for key in 0..KEYS {
            let version = 2 + key as i32;
            self.editor.edit(&self.file, version, (0, 0, "\n")).unwrap();
            self.editor
                .hints(&self.file, version, self.every_line())
                .unwrap();
        }
        let heard = self.editor.hint_changes_within(SERVERS_SAY_IT_WITHIN);
        heard.len()
    }
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_shows_types_and_parameter_names() {
    let project = project(&[("Cargo.toml", CARGO)], "src/main.rs", RETRY);
    let hints = project.hints_when_loaded();
    assert_eq!(
        project.with_the_hints_in_it(&hints),
        [
            "let wait: Duration = BASE * 2u32.pow(exp: attempt);",
            "let first: Duration = wait_for(attempt: 1, most: BASE);",
        ]
    );
    let heard = project.changes_heard_after_each_key();
    println!("rust-analyzer: {heard} changes of hints after {KEYS} keys");
    assert!(heard <= KEYS, "{heard}");
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_shows_types_and_parameter_names() {
    let settings = ("tsconfig.json", "{ \"include\": [\"src\"] }");
    let project = project(&[settings], "src/queue.ts", QUEUE);
    let hints = project.hints_when_loaded();
    assert_eq!(
        project.with_the_hints_in_it(&hints),
        [
            "tries: number = 3",
            "async flush(): Promise<void> {",
            "const batches: Batch[] = this.items.splice(start: 0)",
            "await withRetry(fn: (): Promise<void> => push(batch: batch), tries: this.tries)",
            "isFull(): boolean {",
        ]
    );
    let heard = project.changes_heard_after_each_key();
    println!("tsc: {heard} changes of hints after {KEYS} keys");
    assert!(heard <= KEYS, "{heard}");
}
