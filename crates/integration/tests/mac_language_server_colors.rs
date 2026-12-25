#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, write};
use tako_protocol::language_server::{ColoredName, LineRange, NameKind, RunIn};

const LONGEST_LOAD: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(250);
const EVERY_LINE: LineRange = LineRange { first: 0, last: 99 };
const CARGO: &str = "[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const RETRY: &str = "use std::time::Duration;

const MAX_DELAY: Duration = Duration::from_secs(5);
struct Exponential {
    base: Duration,
}
impl Exponential {
    fn delay(&self, attempt: u32) -> Duration {
        let wait = self.base * 2u32.pow(attempt);
        wait.min(MAX_DELAY)
    }
}
";
const NET: &str = "const MAX_DELAY = 5_000
export async function withRetry<T>(fn: () => Promise<T>): Promise<T> {
  const wait = Math.min(200, MAX_DELAY)
  if (wait > 1) throw new Error('late')
  return await fn()
}
";

struct Project {
    editor: Editor,
    file: PathBuf,
    text: &'static str,
    _repo: tempfile::TempDir,
}

fn project(settings: (&str, &str), file: &str, text: &'static str) -> Project {
    let repo = repo_with_readme("# example\n");
    for (path, text) in [settings, (file, text)] {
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
    fn names_when_loaded(&self) -> Vec<(&'static str, NameKind)> {
        let started = Instant::now();
        loop {
            match self.editor.colors(&self.file, 1, EVERY_LINE) {
                Ok(found) if !found.is_empty() => {
                    return found.iter().map(|name| self.name(name)).collect();
                }
                other => assert!(started.elapsed() < LONGEST_LOAD, "no colors: {other:?}"),
            }
            thread::sleep(POLL);
        }
    }

    fn name(&self, name: &ColoredName) -> (&'static str, NameKind) {
        let line = self.text.lines().nth(name.span.start.line as usize);
        let columns = name.span.start.column as usize..name.span.end.column as usize;
        (&line.unwrap()[columns], name.kind)
    }
}

const C: NameKind = NameKind::Constant;
const F: NameKind = NameKind::Function;
const T: NameKind = NameKind::Type;

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_names_types_constants_and_functions() {
    let project = project(("Cargo.toml", CARGO), "src/lib.rs", RETRY);
    assert_eq!(
        project.names_when_loaded(),
        [
            ("Duration", T),
            ("MAX_DELAY", C),
            ("Duration", T),
            ("Duration", T),
            ("from_secs", F),
            ("Exponential", T),
            ("Duration", T),
            ("Exponential", T),
            ("delay", F),
            ("u32", T),
            ("Duration", T),
            ("pow", F),
            ("min", F),
            ("MAX_DELAY", C),
        ]
    );
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_names_types_constants_and_functions() {
    let settings = ("tsconfig.json", "{ \"include\": [\"src\"] }");
    let project = project(settings, "src/net.ts", NET);
    assert_eq!(
        project.names_when_loaded(),
        [
            ("MAX_DELAY", C),
            ("withRetry", F),
            ("T", T),
            ("fn", F),
            ("Promise", T),
            ("T", T),
            ("Promise", T),
            ("T", T),
            ("Math", T),
            ("min", F),
            ("MAX_DELAY", C),
            ("Error", T),
            ("fn", F),
        ]
    );
}
