#![cfg(target_os = "macos")]

use std::iter;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::git::{new_repo, repo_with_readme};
use tako_integration::language_servers::{Editor, Fakes, place, write, written_by_the_repos_code};
use tako_protocol::language_server::{
    CompletionAsked, FilePlace, FileSymbol, LanguageServerPlaces, LanguageServerProblems,
    PlaceKind, RunIn, ServerState, Severity, SymbolKind, TextPlace,
};
use tako_protocol::types::ClientKind;

const LONGEST_LOAD: Duration = Duration::from_secs(120);
const AFTER_THE_LOAD: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(250);
const RAN: &str = "ran.txt";

const CARGO: &str = "[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const BUILD: &str = "fn main() {\n    let repo = std::env::current_dir().unwrap();\n    let ran = std::env::temp_dir().join(\"ran.txt\");\n    std::fs::write(ran, format!(\"{}\\n\", repo.display())).unwrap();\n}\n";
const RUST: [(&str, &str); 4] = [
    ("Cargo.toml", CARGO),
    ("build.rs", BUILD),
    ("src/tools.rs", "pub fn delay() {}\n"),
    ("src/main.rs", "mod tools;\nfn main() { tools::delay(); }\n"),
];

const TSCONFIG: &str = r#"{
    "include": ["src"],
    "contentMappers": [{ "package": "example-mapper", "extensions": [".note"] }]
}"#;
const MAPPER: &str = r#"{
    "name": "example-mapper",
    "version": "1.0.0",
    "typescript": { "contentMapper": { "exec": ["/bin/sh", "./mapper.sh"] } }
}"#;
const TYPESCRIPT: [(&str, &str); 6] = [
    ("tsconfig.json", TSCONFIG),
    ("node_modules/example-mapper/package.json", MAPPER),
    (
        "node_modules/example-mapper/mapper.sh",
        "(cd ../.. && pwd -P) > \"$TMPDIR/ran.txt\"\n",
    ),
    ("src/page.note", "A note\n"),
    ("src/tools.ts", "export function delay() {}\n"),
    (
        "src/app.ts",
        "import { delay } from \"./tools\";\nimport \"./page.note\";\ndelay();\n",
    ),
];

struct Project {
    editor: Editor,
    root: PathBuf,
    _yours: tempfile::TempDir,
}

fn project(files: &[(&str, &str)]) -> Project {
    project_in(repo_with_readme("# example\n"), files)
}

fn project_in(repo: tempfile::TempDir, files: &[(&str, &str)]) -> Project {
    write_all(repo.path(), files);
    let editor = Editor::open_with_your_programs(&fakes(), repo.path());
    Project {
        editor,
        root: repo.path().to_path_buf(),
        _yours: repo,
    }
}

fn your_home_with(files: &[(&str, &str)]) -> Project {
    let repo = tempfile::tempdir().unwrap();
    write_all(repo.path(), files);
    let editor = Editor::open_your_home_with_your_programs(&fakes(), repo.path());
    Project {
        editor,
        root: repo.path().to_path_buf(),
        _yours: repo,
    }
}

fn scratch_folder_with(files: &[(&str, &str)]) -> Project {
    let yours = tempfile::tempdir().unwrap();
    let mut editor = Editor::open_with_your_programs(&fakes(), yours.path());
    let app = editor.arms.takod.connect_as(ClientKind::App);
    let opened = app.open_new_session(Vec::new(), None).unwrap();
    let root = opened.scratch.unwrap();
    editor.arms.session = opened.session;
    write_all(&root, files);
    Project {
        editor,
        root,
        _yours: yours,
    }
}

fn write_all(folder: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        write(folder, path, text);
    }
}

fn fakes() -> Fakes<'static> {
    Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    }
}

impl Project {
    fn path(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    fn has_run_its_code(&self) -> bool {
        written_by_the_repos_code(&self.root, RAN).is_some()
    }

    fn definition(&self, file: &Path, at: TextPlace) -> Vec<FilePlace> {
        let started = Instant::now();
        loop {
            match self.editor.definition(file, 1, at) {
                Ok(places) if !places.is_empty() => return places,
                other => assert!(
                    started.elapsed() < LONGEST_LOAD,
                    "no definition in time: {other:?}"
                ),
            }
            thread::sleep(POLL);
        }
    }

    fn run(&self, file: &str) -> PathBuf {
        let file = self.path(file);
        self.editor.open_text(&file);
        self.editor.choose(&file, RunIn::YourFolder, RunIn::Off);
        file
    }

    fn places(&self, kind: PlaceKind, file: &Path, at: TextPlace) -> LanguageServerPlaces {
        self.editor.places(kind, file, 1, at).unwrap()
    }

    fn problems_of(&self, version: i32) -> LanguageServerProblems {
        loop {
            let found = self.editor.next_problems();
            if found.version == Some(version) {
                return found;
            }
        }
    }

    fn check(&self, file: &str, name: TextPlace, defined_in: &str, defined_at: TextPlace) {
        let file = self.path(file);
        self.editor.open_text(&file);
        self.editor.choose(&file, RunIn::YourFolder, RunIn::Off);
        let places = self.definition(&file, name);
        assert_eq!(places[0].path, self.path(defined_in));
        assert_eq!(places[0].at, defined_at);
        thread::sleep(AFTER_THE_LOAD);
        assert!(!self.has_run_its_code());

        self.editor
            .choose(&file, RunIn::YourFolder, RunIn::YourFolder);
        let started = Instant::now();
        while !self.has_run_its_code() {
            assert!(
                started.elapsed() < LONGEST_LOAD,
                "the repo's code didn't run"
            );
            thread::sleep(POLL);
        }
    }
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_runs_a_build_script_only_when_you_allowed_it() {
    let project = project(&RUST);
    project.check("src/main.rs", place(1, 20), "src/tools.rs", place(0, 7));
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_runs_a_content_mapper_only_when_you_allowed_it() {
    let project = project(&TYPESCRIPT);
    project.check("src/app.ts", place(2, 1), "src/tools.ts", place(0, 16));
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_shows_a_syntax_error_without_cargo_check() {
    let project = project(&RUST);
    let file = project.path("src/main.rs");
    let main = "mod tools;\nfn main() { tools::delay()";
    write(&project.root, "src/main.rs", main);
    project.editor.open_text(&file);
    project.editor.choose(&file, RunIn::YourFolder, RunIn::Off);
    let found = project.problems_of(1).problems;
    assert_eq!(found[0].severity, Severity::Error);
    assert_eq!(found[0].code.as_deref(), Some("syntax-error"));

    let end = main.len();
    project.editor.edit(&file, 2, (end, end, " }\n")).unwrap();
    while !project.problems_of(2).problems.is_empty() {}
    assert!(!project.has_run_its_code());
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_shows_the_problems_of_your_unsaved_text_and_of_other_files() {
    let project = project(&TYPESCRIPT);
    let tools = project.path("src/tools.ts");
    write(
        &project.root,
        "src/use.ts",
        "import { delay } from \"./tools\";\ndelay();\n",
    );
    let file = project.path("src/use.ts");
    project.editor.open_text(&file);
    project.editor.choose(&file, RunIn::YourFolder, RunIn::Off);
    project.editor.next_state(ServerState::Running);
    assert_eq!(project.problems_of(1).problems, []);

    let argument = "import { delay } from \"./tools\";\ndelay(".len();
    let edit = (argument, argument, "\"no\"");
    project.editor.edit(&file, 2, edit).unwrap();
    let found = project.problems_of(2).problems;
    assert_eq!(
        (found[0].start, found[0].severity),
        (place(1, 6), Severity::Error)
    );
    assert_eq!(found[0].code.as_deref(), Some("2554"));

    std::fs::write(&tools, "export function delay(_: string) {}\n").unwrap();
    assert_eq!(project.problems_of(2).problems, []);
}

const RUST_WITH_AN_ERROR: &str = "fn delay() {}\nfn main() { delay(); let wait: u32 = \"no\"; }\n";
const MAIN_WITH_AN_ERROR: &str =
    "mod tools;\nfn main() { tools::delay(); let wait: u32 = \"no\"; }\n";
const RUST_PROJECT: [(&str, &str); 3] = [
    ("Cargo.toml", CARGO),
    ("src/tools.rs", "pub fn delay() {}\n"),
    ("src/main.rs", MAIN_WITH_AN_ERROR),
];
const TYPESCRIPT_PROJECT: [(&str, &str); 3] = [
    ("tsconfig.json", "{ \"include\": [\"src\"] }"),
    ("src/tools.ts", "export function delay() {}\n"),
    (
        "src/app.ts",
        "import { delay } from \"./tools\";\ndelay();\nlet wait: number = \"no\";\n",
    ),
];
const TYPESCRIPT_WITH_AN_ERROR: &str =
    "function delay() {}\ndelay();\nlet wait: number = \"no\";\n";

struct Shown<'a> {
    file: &'a str,
    name: TextPlace,
    defined_in: &'a str,
    defined_at: TextPlace,
    repo_code: RunIn,
    problem: &'a str,
}

impl Project {
    fn shows(&self, shown: &Shown<'_>) {
        let file = self.path(shown.file);
        let choices = self.editor.choices(&file);
        assert!(!choices.has_repo);
        self.editor.open_text(&file);
        self.editor
            .choose(&file, RunIn::YourFolder, shown.repo_code);
        let found = self.definition(&file, shown.name);
        assert_eq!(found[0].path, self.path(shown.defined_in));
        assert_eq!(found[0].at, shown.defined_at);
        let has_the_problem = |found: LanguageServerProblems| {
            let mut problems = found.problems.into_iter();
            problems.any(|problem| problem.code.as_deref() == Some(shown.problem))
        };
        while !has_the_problem(self.problems_of(1)) {}
    }
}

fn with_no_git_and_with_no_commit(files: &[(&str, &str)], shown: &Shown<'_>) {
    for folder in [tempfile::tempdir().unwrap(), new_repo()] {
        project_in(folder, files).shows(shown);
    }
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_works_in_a_folder_with_no_repo() {
    let main = Shown {
        file: "src/main.rs",
        name: place(1, 20),
        defined_in: "src/tools.rs",
        defined_at: place(0, 7),
        repo_code: RunIn::YourFolder,
        problem: "E0308",
    };
    with_no_git_and_with_no_commit(&RUST_PROJECT, &main);
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_works_in_a_scratch_folder_and_never_runs_its_code() {
    let main = Shown {
        file: "src/main.rs",
        name: place(1, 20),
        defined_in: "src/tools.rs",
        defined_at: place(0, 7),
        repo_code: RunIn::Off,
        problem: "E0308",
    };
    let files = [
        RUST_PROJECT[0],
        RUST_PROJECT[1],
        RUST_PROJECT[2],
        ("build.rs", BUILD),
    ];
    let project = scratch_folder_with(&files);
    project.shows(&main);
    thread::sleep(AFTER_THE_LOAD);
    assert!(!project.has_run_its_code());
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_works_in_a_scratch_folder() {
    let app = Shown {
        file: "src/app.ts",
        name: place(1, 1),
        defined_in: "src/tools.ts",
        defined_at: place(0, 16),
        repo_code: RunIn::Off,
        problem: "2322",
    };
    scratch_folder_with(&TYPESCRIPT_PROJECT).shows(&app);
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_works_for_a_project_deep_in_the_folder() {
    let main = Shown {
        file: "week-1/api/src/main.rs",
        name: place(1, 20),
        defined_in: "week-1/api/src/tools.rs",
        defined_at: place(0, 7),
        repo_code: RunIn::YourFolder,
        problem: "E0308",
    };
    let files = RUST_PROJECT.map(|(path, text)| (format!("week-1/api/{path}"), text));
    let files = files.each_ref().map(|(path, text)| (path.as_str(), *text));
    with_no_git_and_with_no_commit(&files, &main);
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_works_for_a_single_file() {
    let single = Shown {
        file: "a.rs",
        name: place(1, 13),
        defined_in: "a.rs",
        defined_at: place(0, 3),
        repo_code: RunIn::Off,
        problem: "E0308",
    };
    let files = [("a.rs", RUST_WITH_AN_ERROR)];
    with_no_git_and_with_no_commit(&files, &single);
    your_home_with(&files).shows(&single);
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_works_in_a_folder_with_no_repo() {
    let app = Shown {
        file: "src/app.ts",
        name: place(1, 1),
        defined_in: "src/tools.ts",
        defined_at: place(0, 16),
        repo_code: RunIn::Off,
        problem: "2322",
    };
    with_no_git_and_with_no_commit(&TYPESCRIPT_PROJECT, &app);
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_works_for_a_single_file() {
    let single = Shown {
        file: "a.ts",
        name: place(1, 1),
        defined_in: "a.ts",
        defined_at: place(0, 9),
        repo_code: RunIn::Off,
        problem: "2322",
    };
    let files = [("a.ts", TYPESCRIPT_WITH_AN_ERROR)];
    with_no_git_and_with_no_commit(&files, &single);
    your_home_with(&files).shows(&single);
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_reads_only_the_files_you_open_in_your_home() {
    let project = your_home_with(&[
        ("tsconfig.json", "{ \"include\": [\"**/*\"] }"),
        ("a.ts", "export function delay() {}\n"),
        (
            "private/b.ts",
            "import { delay } from \"../a\";\ndelay();\n",
        ),
    ]);
    let file = project.run("a.ts");
    let name = place(0, 16);
    project.definition(&file, name);
    let uses = project.places(PlaceKind::Uses, &file, name);
    assert_eq!((uses.total, uses.places), (0, Vec::new()));
}

impl Project {
    fn row_docs(&self, file: &Path, at: TextPlace, name: &str) -> (Option<String>, String) {
        let editor = &self.editor;
        let asked = CompletionAsked::Typing;
        let rows = editor.complete(file, 1, at, asked).unwrap();
        let row = rows.iter().position(|row| row.label == name);
        let row = row.unwrap_or_else(|| panic!("no {name} in {rows:?}"));
        let docs = editor.completion_docs(file, 1).unwrap().swap_remove(row);
        let detail = rows[row].detail.clone().or(docs.detail);
        (detail, docs.docs.unwrap_or_default())
    }
}

const SLEEP_IN_TYPESCRIPT: [(&str, &str); 3] = [
    ("tsconfig.json", "{ \"include\": [\"src\"] }"),
    (
        "src/time.ts",
        "/** Waits. */\nexport function sleep(ms: number, why = \"\") {}\n",
    ),
    (
        "src/net.ts",
        "import { sleep } from \"./time\";\nsleep(1, );\nsle\n",
    ),
];

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_completes_a_name_and_shows_its_signature() {
    let project = project(&SLEEP_IN_TYPESCRIPT);
    let net = project.run("src/net.ts");
    project.definition(&net, place(1, 1));
    let (detail, docs) = project.row_docs(&net, place(2, 3), "sleep");
    assert!(detail.unwrap().contains("ms: number"));
    assert_eq!(docs, "Waits.");
    let signature = project.editor.signature(&net, 1, place(1, 9)).unwrap();
    let signature = signature.unwrap();
    assert_eq!((signature.parameters.len(), signature.active), (2, Some(1)));
    assert!(signature.label.starts_with("sleep("));
}

const SLEEP_IN_RUST: [(&str, &str); 3] = [
    ("Cargo.toml", CARGO),
    (
        "src/tools.rs",
        "/// Waits like [`Timer`].\n///\n/// ```\n/// sleep(1);\n/// ```\npub fn sleep(ms: u64, why: &str) {}\npub struct Timer;\n",
    ),
    (
        "src/main.rs",
        "mod tools;\nfn main() {\n    tools::sleep(1, );\n    tools::\n}\n",
    ),
];

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_completes_a_name_and_shows_its_signature() {
    let project = project(&SLEEP_IN_RUST);
    let main = project.run("src/main.rs");
    project.definition(&main, place(2, 12));
    let (detail, docs) = project.row_docs(&main, place(3, 11), "sleep");
    assert_eq!(detail.as_deref(), Some("fn(u64, &str)"));
    assert!(docs.starts_with("Waits like [`Timer`].\n"), "{docs}");
    assert!(docs.ends_with("```rust\nsleep(1);\n```"), "{docs}");
    let signature = project.editor.signature(&main, 1, place(2, 20)).unwrap();
    let signature = signature.unwrap();
    assert_eq!((signature.parameters.len(), signature.active), (2, Some(1)));
}

fn lines(found: &LanguageServerPlaces) -> Vec<(String, u32, &str, &str)> {
    let shown = |place: &FilePlace| place.path.file_name().unwrap().display().to_string();
    found
        .places
        .iter()
        .map(|place| {
            let name = &place.text[place.name.start as usize..place.name.end as usize];
            (shown(place), place.at.line, name, place.text.as_str())
        })
        .collect()
}

fn line<'a>(
    file: &str,
    line: u32,
    name: &'a str,
    text: &'a str,
) -> (String, u32, &'a str, &'a str) {
    (file.to_string(), line, name, text)
}

const USES_IN_TYPESCRIPT: [(&str, &str); 3] = [
    ("tsconfig.json", "{ \"include\": [\"src\"] }"),
    (
        "src/time.ts",
        "export function sleep(ms: number) {}\nexport interface Shape {}\nexport class Square implements Shape {}\nexport const lonely = 1;\n",
    ),
    (
        "src/net.ts",
        "import { Shape, sleep } from \"./time\";\n  sleep(1);\nlet shape: Shape;\n",
    ),
];

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_answers_a_definition_with_its_own_place_and_finds_its_uses() {
    let project = project(&USES_IN_TYPESCRIPT);
    let time = project.run("src/time.ts");
    let name = place(0, 18);
    let itself = project.definition(&time, name);
    assert_eq!((&itself[0].path, itself[0].at), (&time, place(0, 16)));

    let uses = project.places(PlaceKind::Uses, &time, name);
    let import = "import { Shape, sleep } from \"./time\";";
    let expected = [
        line("net.ts", 0, "sleep", import),
        line("net.ts", 1, "sleep", "sleep(1);"),
    ];
    assert_eq!(lines(&uses), expected);

    let net = project.path("src/net.ts");
    project.editor.open_text(&net);
    let from_a_use = project.places(PlaceKind::Uses, &net, place(1, 4));
    assert_eq!(lines(&from_a_use), expected);

    let unused = project.places(PlaceKind::Uses, &time, place(3, 14));
    assert_eq!((unused.total, unused.places), (0, Vec::new()));
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_finds_types_and_implementations() {
    let project = project(&USES_IN_TYPESCRIPT);
    let net = project.run("src/net.ts");
    project.definition(&net, place(1, 4));
    let kind_of = project.places(PlaceKind::TypeDefinition, &net, place(2, 5));
    let interface = line("time.ts", 1, "Shape", "export interface Shape {}");
    assert_eq!(lines(&kind_of), [interface]);
    let implementations = project.places(PlaceKind::Implementation, &net, place(2, 13));
    let class = line(
        "time.ts",
        2,
        "Square",
        "export class Square implements Shape {}",
    );
    assert_eq!(lines(&implementations), [class]);
}

const USES_IN_RUST: [(&str, &str); 3] = [
    ("Cargo.toml", CARGO),
    (
        "src/tools.rs",
        "pub trait Wait {}\npub struct Fixed;\nimpl Wait for Fixed {}\npub fn delay() {}\n",
    ),
    ("src/main.rs", "mod tools;\nfn main() { tools::delay(); }\n"),
];

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_finds_the_uses_and_the_declaration_of_a_definition() {
    let project = project(&USES_IN_RUST);
    let main = project.run("src/main.rs");
    let call = place(1, 20);
    assert_eq!(project.definition(&main, call)[0].at, place(3, 7));
    let declaration = project.places(PlaceKind::Declaration, &main, call);
    assert_eq!(declaration.places[0].at, place(3, 7));

    let tools = project.path("src/tools.rs");
    project.editor.open_text(&tools);
    let uses = project.places(PlaceKind::Uses, &tools, place(3, 8));
    let call = line("main.rs", 1, "delay", "fn main() { tools::delay(); }");
    assert_eq!(lines(&uses), [call]);
    let implementations = project.places(PlaceKind::Implementation, &tools, place(0, 11));
    assert_eq!(implementations.total, 1);
}

const QUEUE: &str = "export interface SyncQueueOptions {
  maxItems: number;
}

export class SyncQueue {
  private items: string[] = [];
  constructor(private options: SyncQueueOptions) {}

  async flush(): Promise<void> {
    const batch = this.items;
    batch.forEach((item) => console.log(item));
  }
}

export type Batch = string[];
";

fn outline(symbols: &[FileSymbol]) -> Vec<String> {
    symbols
        .iter()
        .flat_map(|symbol| {
            let below = outline(&symbol.children).into_iter();
            let below = below.map(|child| format!("  {child}"));
            iter::once(format!("{} {:?}", symbol.name, symbol.kind)).chain(below)
        })
        .collect()
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_lists_the_names_in_a_file_and_finds_the_same_symbol() {
    let files = [USES_IN_TYPESCRIPT[0], ("src/queue.ts", QUEUE)];
    let project = project(&files);
    let queue = project.run("src/queue.ts");
    project.definition(&queue, place(9, 11));

    let symbols = project.editor.symbols(&queue, 1).unwrap();
    let expected = [
        "SyncQueueOptions Interface",
        "  maxItems Property",
        "SyncQueue Class",
        "  items Property",
        "  constructor Constructor",
        "  options Property",
        "  flush Method",
        "Batch Type",
    ];
    assert_eq!(outline(&symbols), expected);
    let flush = &symbols[1].children[3];
    assert_eq!((flush.at, flush.span.end), (place(8, 8), place(11, 3)));

    let same = project.editor.same_symbol(&queue, 1, place(9, 11)).unwrap();
    let starts: Vec<TextPlace> = same.iter().map(|span| span.start).collect();
    assert_eq!(starts, [place(9, 10), place(10, 4)]);
}

const QUEUE_IN_RUST: &str = "pub struct SyncQueue {
    items: Vec<String>,
}

impl SyncQueue {
    pub fn flush(&mut self) {
        let batch = &self.items;
        println!(\"{batch:?}\");
    }
}

pub enum Batch {
    Empty,
}
";

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_lists_the_names_in_a_file_and_finds_the_same_symbol() {
    let files = [
        RUST[0],
        ("src/main.rs", "mod queue;\nfn main() {}\n"),
        ("src/queue.rs", QUEUE_IN_RUST),
    ];
    let project = project(&files);
    let queue = project.run("src/queue.rs");
    project.definition(&queue, place(7, 20));

    let symbols = project.editor.symbols(&queue, 1).unwrap();
    let expected = [
        "SyncQueue Struct",
        "  items Field",
        "impl SyncQueue Impl",
        "  flush Method",
        "Batch Enum",
        "  Empty Variant",
    ];
    assert_eq!(outline(&symbols), expected);
    let flush = &symbols[1].children[0];
    assert_eq!((flush.at, flush.span.end), (place(5, 11), place(8, 5)));

    let same = project.editor.same_symbol(&queue, 1, place(6, 13)).unwrap();
    let starts: Vec<TextPlace> = same.iter().map(|span| span.start).collect();
    assert_eq!(starts, [place(6, 12), place(7, 19)]);
}

impl Project {
    fn found(&self, query: &str) -> Vec<(String, SymbolKind, String, TextPlace)> {
        let started = Instant::now();
        loop {
            let found = self.editor.find_symbols(query).unwrap();
            if !found.symbols.is_empty() {
                let symbols = found.symbols.into_iter();
                return symbols
                    .map(|symbol| {
                        let file = symbol.path.file_name().unwrap().display().to_string();
                        (symbol.name, symbol.kind, file, symbol.at)
                    })
                    .collect();
            }
            assert!(started.elapsed() < LONGEST_LOAD, "no {query}: {found:?}");
            thread::sleep(POLL);
        }
    }
}

fn found(
    name: &str,
    kind: SymbolKind,
    file: &str,
    at: TextPlace,
) -> (String, SymbolKind, String, TextPlace) {
    (name.to_string(), kind, file.to_string(), at)
}

const RETRY_IN_RUST: &str = "pub struct Retry { pub retry_count: u32 }
pub type Retries = Vec<Retry>;
impl Retry {
    pub fn retry_after(&self) -> u32 { let retry_local = 1; retry_local }
}
/* 🐙 */ pub const RETRY: u32 = 1;
";

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_finds_every_name_in_the_repo() {
    let files = [
        RUST[0],
        RUST[2],
        ("src/main.rs", "mod tools;\nmod retry;\nfn main() {}\n"),
    ];
    let project = project(&files);
    write(&project.root, "src/retry.rs", RETRY_IN_RUST);
    project.run("src/main.rs");
    let column = RETRY_IN_RUST.lines().nth(5).unwrap().find("RETRY").unwrap();
    let expected = [
        found("retry", SymbolKind::Module, "main.rs", place(1, 4)),
        found("Retry", SymbolKind::Struct, "retry.rs", place(0, 11)),
        found(
            "RETRY",
            SymbolKind::Constant,
            "retry.rs",
            place(5, column as u32),
        ),
        found(
            "retry_after",
            SymbolKind::Function,
            "retry.rs",
            place(3, 11),
        ),
    ];
    assert_eq!(project.found("retry"), expected);
    let types = project.found("retries");
    assert_eq!(
        types[0],
        found("Retries", SymbolKind::Type, "retry.rs", place(1, 9))
    );
}

const RETRY_IN_TYPESCRIPT: &str = "export type RetryState = { retryCount: number }
export class Retry { retryNow() { const retryLocal = 1; return retryLocal } }
/* 🐙 */ export const retryOnce = () => 1
export function retry(retryArgument: number) { return retryArgument }
";

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_finds_every_name_in_the_repo() {
    let files = [
        USES_IN_TYPESCRIPT[0],
        USES_IN_TYPESCRIPT[1],
        ("src/retry.ts", RETRY_IN_TYPESCRIPT),
        (
            "node_modules/lib/index.d.ts",
            "export function retryInALibrary(): void\n",
        ),
        (
            "src/lib.ts",
            "import { retryInALibrary } from \"lib\";\nretryInALibrary();\n",
        ),
    ];
    let project = project(&files);
    project.run("src/time.ts");
    let column = RETRY_IN_TYPESCRIPT
        .lines()
        .nth(2)
        .unwrap()
        .find("retryOnce");
    let variable = |name, at| found(name, SymbolKind::Variable, "retry.ts", at);
    let expected = [
        found("Retry", SymbolKind::Class, "retry.ts", place(1, 13)),
        found("retry", SymbolKind::Function, "retry.ts", place(3, 16)),
        found("retryCount", SymbolKind::Property, "retry.ts", place(0, 27)),
        variable("retryLocal", place(1, 40)),
        found("retryNow", SymbolKind::Method, "retry.ts", place(1, 21)),
        variable("retryOnce", place(2, column.unwrap() as u32)),
        found("RetryState", SymbolKind::Type, "retry.ts", place(0, 12)),
    ];
    assert_eq!(project.found("retry"), expected);
}
