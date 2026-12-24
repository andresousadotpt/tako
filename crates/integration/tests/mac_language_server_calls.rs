#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, write};
use tako_protocol::language_server::{
    CallDirection, CallsOf, FunctionCall, LanguageServerCalls, RunIn, TextPlace,
};

const LONGEST_LOAD: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(250);
const CARGO: &str = "[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const RUST: [(&str, &str); 3] = [
    ("Cargo.toml", CARGO),
    (
        "src/queue.rs",
        "pub fn flush() {\n    push();\n    Vec::<u8>::new().clear();\n}\nfn push() {}\npub const TRIES: u32 = 3;\n",
    ),
    (
        "src/main.rs",
        "mod queue;\nfn start_sync() {\n    queue::flush();\n}\nfn main() {\n    start_sync();\n}\n",
    ),
];
const TYPESCRIPT: [(&str, &str); 3] = [
    ("tsconfig.json", "{ \"include\": [\"src\"] }"),
    (
        "src/queue.ts",
        "export function flush() {\n  push()\n  return [1].splice(0)\n}\nfunction push() {}\nexport const tries = 3\n",
    ),
    (
        "src/start.ts",
        "import { flush } from \"./queue\"\nfunction startSync() {\n  flush()\n}\nfunction main() {\n  startSync()\n}\nflush()\nmain()\n",
    ),
];

struct Project {
    editor: Editor,
    repo: tempfile::TempDir,
    file: PathBuf,
}

fn project(files: &[(&str, &str)], file: &str) -> Project {
    let repo = repo_with_readme("# example\n");
    for (path, text) in files {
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
    Project { editor, repo, file }
}

impl Project {
    fn calls(&self, of: CallsOf, direction: CallDirection) -> LanguageServerCalls {
        let found = self.editor.calls(&self.file, 1, of, direction);
        found.expect("the server answers")
    }

    fn callers_when_loaded(&self, at: TextPlace) -> LanguageServerCalls {
        let started = Instant::now();
        loop {
            let of = CallsOf::At(at);
            let found = self.editor.calls(&self.file, 1, of, CallDirection::Callers);
            match found {
                Ok(found) if found.total > 0 => return found,
                other => assert!(started.elapsed() < LONGEST_LOAD, "no callers: {other:?}"),
            }
            thread::sleep(POLL);
        }
    }

    fn shown(&self, found: &LanguageServerCalls) -> Vec<String> {
        let shown = |call: &FunctionCall| {
            let path = call.path.strip_prefix(self.repo.path());
            let path = path.map_or(call.path.file_name().unwrap().as_ref(), |path| path);
            let (line, column) = (call.at.start.line + 1, call.at.start.column + 1);
            format!("{} {}:{line}:{column}", call.name, path.display())
        };
        found.calls.iter().map(shown).collect()
    }
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_finds_callers_and_callees_level_by_level() {
    let project = project(&RUST, "src/queue.rs");
    let callers = project.callers_when_loaded(place(0, 9));
    assert_eq!(project.shown(&callers), ["start_sync src/main.rs:2:4"]);
    let deeper = CallsOf::Call(callers.calls[0].id);
    let deeper = project.calls(deeper, CallDirection::Callers);
    assert_eq!(project.shown(&deeper), ["main src/main.rs:5:4"]);
    let last = CallsOf::Call(deeper.calls[0].id);
    assert_eq!(project.calls(last, CallDirection::Callers).total, 0);

    let flush = CallsOf::Call(callers.function.unwrap());
    let callees = project.calls(flush, CallDirection::Callees);
    let shown = project.shown(&callees);
    assert!(
        shown.contains(&"push src/queue.rs:5:4".to_string()),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|call| call.starts_with("clear mod.rs:")),
        "{shown:?}"
    );
    let none = project.calls(CallsOf::At(place(5, 11)), CallDirection::Callers);
    assert_eq!(none.function, None);
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_finds_callers_and_callees_level_by_level() {
    let project = project(&TYPESCRIPT, "src/queue.ts");
    let callers = project.callers_when_loaded(place(0, 17));
    let shown = ["start.ts src/start.ts:8:1", "startSync src/start.ts:2:10"];
    let mut found = project.shown(&callers);
    found.sort();
    assert_eq!(found, shown);
    let start = callers.calls.iter().find(|call| call.name == "startSync");
    let deeper = project.calls(CallsOf::Call(start.unwrap().id), CallDirection::Callers);
    assert_eq!(project.shown(&deeper), ["main src/start.ts:5:10"]);

    let flush = CallsOf::Call(callers.function.unwrap());
    let mut callees = project.shown(&project.calls(flush, CallDirection::Callees));
    callees.sort();
    assert_eq!(callees[0], "push src/queue.ts:5:10");
    assert!(
        callees[1].starts_with("splice lib.es5.d.ts:"),
        "{callees:?}"
    );
    let none = project.calls(CallsOf::At(place(5, 14)), CallDirection::Callers);
    assert_eq!(none.function, None);
}
