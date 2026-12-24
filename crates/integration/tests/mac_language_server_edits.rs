#![cfg(target_os = "macos")]

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, write};
use tako_protocol::code;
use tako_protocol::language_server::{
    CompletionAsked, CompletionRow, EditAction, EditSet, FileEdits, Fix, Indent, RunIn, SpanEdit,
    TextPlace, TextSpan,
};

const LONGEST_LOAD: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(250);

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

#[track_caller]
fn when_loaded<T>(mut ask: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = ask() {
            return found;
        }
        assert!(started.elapsed() < LONGEST_LOAD, "no answer in time");
        thread::sleep(POLL);
    }
}

impl Project {
    #[track_caller]
    fn fix(&self, at: TextPlace, title: &str) -> Vec<SpanEdit> {
        let caret = TextSpan { start: at, end: at };
        let is_it = |fix: &Fix| fix.title.contains(title);
        let fix = when_loaded(|| {
            let fixes = self.editor.fixes(&self.file, 1, caret).ok()?;
            fixes.into_iter().find(is_it)
        });
        self.edits(EditAction::Fix { id: fix.id })
    }

    #[track_caller]
    fn edits(&self, action: EditAction) -> Vec<SpanEdit> {
        only_file(self.set(&action), &self.file)
    }

    #[track_caller]
    fn set(&self, action: &EditAction) -> EditSet {
        when_loaded(|| {
            let made = self.editor.make_edits(&self.file, 1, action.clone());
            made.ok()
        })
    }

    #[track_caller]
    fn renamed(&self, at: TextPlace, name: &str) -> Vec<(PathBuf, String)> {
        let name = name.to_string();
        let set = self.set(&EditAction::Rename { at, name });
        let text_after = |file: &FileEdits| {
            let text = fs::read_to_string(&file.path).unwrap();
            let inside = file.path.strip_prefix(self.repo.path()).unwrap();
            (inside.to_path_buf(), applied(&text, &file.edits))
        };
        let mut texts: Vec<_> = set.files.iter().map(text_after).collect();
        texts.sort();
        texts
    }

    #[track_caller]
    fn import_of(&self, at: TextPlace, name: &str) -> (String, Vec<SpanEdit>) {
        let editor = &self.editor;
        let (row, source) = when_loaded(|| {
            let asked = CompletionAsked::Key;
            let rows = editor.complete(&self.file, 1, at, asked).ok()?;
            let is_it = |row: &CompletionRow| row.label == name && row.needs_import;
            let row = rows.iter().position(is_it)?;
            Some((row, rows[row].detail.clone()?))
        });
        let docs = editor.completion_docs(&self.file, 1).unwrap();
        (source, docs[row].import.clone())
    }
}

fn only_file(set: EditSet, file: &Path) -> Vec<SpanEdit> {
    assert_eq!(set.files.len(), 1);
    let changed = set.files.into_iter().next().unwrap();
    assert_eq!(changed.path, file);
    changed.edits
}

fn applied(text: &str, edits: &[SpanEdit]) -> String {
    let offset = |place: TextPlace| {
        let lines = text.split_inclusive('\n').take(place.line as usize);
        lines.map(str::len).sum::<usize>() + place.column as usize
    };
    let mut changed = text.to_string();
    for edit in edits.iter().rev() {
        let span = offset(edit.span.start)..offset(edit.span.end);
        changed.replace_range(span, &edit.text);
    }
    changed
}

const CARGO: &str = "[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const RUST: &str = "fn main() {
    let crab = \"🦀\"; let wait = Duration::from_secs(1);
  drop((crab,wait));
}
";
const RUST_IMPORT: &str = "use std::time::Duration;\n";

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_fixes_and_formats_a_file() {
    let files = [("Cargo.toml", CARGO), ("src/main.rs", RUST)];
    let project = project(&files, "src/main.rs");
    let column = RUST.lines().nth(1).unwrap().find("Duration").unwrap();
    let column = u32::try_from(column).unwrap();
    let fixed = project.fix(place(1, column), "std::time::Duration");
    let fixed = applied(RUST, &fixed);
    assert!(fixed.starts_with(RUST_IMPORT), "{fixed}");
    assert!(fixed.ends_with(RUST), "{fixed}");
    let indent = Indent::Spaces(4);
    let formatted = project.edits(EditAction::Format { indent });
    let expected = "fn main() {
    let crab = \"🦀\";
    let wait = Duration::from_secs(1);
    drop((crab, wait));
}
";
    assert_eq!(applied(RUST, &formatted), expected);
    let (source, import) = project.import_of(place(1, column + 8), "Duration");
    assert_eq!(source, RUST_IMPORT.trim_end().trim_end_matches(';'));
    assert!(applied(RUST, &import).starts_with(RUST_IMPORT));
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_says_why_it_cant_format() {
    let broken = "fn main() {\n    let a = 1\n    drop(a);\n}\n";
    let files = [("Cargo.toml", CARGO), ("src/main.rs", broken)];
    let project = project(&files, "src/main.rs");
    let indent = Indent::Spaces(4);
    let format = || {
        let format = EditAction::Format { indent };
        project.editor.make_edits(&project.file, 1, format)
    };
    let error = when_loaded(|| {
        let error = rpc_error(format());
        (error.code == code::CANT_MAKE_EDIT).then_some(error)
    });
    assert_eq!(error.message, "expected “;” on line 2");
}

const TIME: &str = "export function sleep(ms: number) {}\nexport const once = 1;\n";
const TYPESCRIPT: &str = "import { b } from \"./b\";
import { a } from \"./a\";

export function run() {
  const crab = \"🦀\"; sleep( 1 );
    return [a,b,crab];
}
";

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_fixes_formats_and_organizes_the_imports_of_a_file() {
    let files = [
        ("tsconfig.json", "{ \"include\": [\"src\"] }"),
        ("src/time.ts", TIME),
        ("src/a.ts", "export const a = 1;\n"),
        ("src/b.ts", "export const b = 1;\n"),
        ("src/net.ts", TYPESCRIPT),
    ];
    let project = project(&files, "src/net.ts");
    let column = TYPESCRIPT.lines().nth(4).unwrap().find("sleep").unwrap();
    let column = u32::try_from(column).unwrap();
    let import = "import { sleep } from \"./time\";\n";
    let fixed = project.fix(place(4, column), "./time");
    assert!(applied(TYPESCRIPT, &fixed).contains(import));
    let indent = Indent::Spaces(2);
    let formatted = project.edits(EditAction::Format { indent });
    let formatted = applied(TYPESCRIPT, &formatted);
    assert!(
        formatted.contains("  const crab = \"🦀\"; sleep(1);\n  return [a, b, crab];\n"),
        "{formatted}"
    );
    let organized = project.edits(EditAction::OrganizeImports);
    let organized = applied(TYPESCRIPT, &organized);
    let sorted = "import { a } from \"./a\";\nimport { b } from \"./b\";\n\n";
    assert!(organized.starts_with(sorted), "{organized}");
    let (source, edits) = project.import_of(place(4, column + 5), "sleep");
    assert_eq!(source, "./time");
    assert!(applied(TYPESCRIPT, &edits).contains(import));
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_runs_no_formatter_of_a_repo_you_didnt_accept() {
    let files = [("Cargo.toml", CARGO), ("src/main.rs", RUST)];
    let project = project(&files, "src/main.rs");
    let indent = Indent::Spaces(4);
    project.edits(EditAction::Format { indent });
    let ran = project.repo.path().join("ran.txt");
    let command = format!("touch {}", ran.display());
    write(
        project.repo.path(),
        "rust-analyzer.toml",
        &format!("rustfmt.overrideCommand = [\"/bin/sh\", \"-c\", \"{command}\"]\n"),
    );
    let format = EditAction::Format { indent };
    let refused = rpc_error(project.editor.make_edits(&project.file, 1, format));
    assert_eq!(refused.code, code::LANGUAGE_SERVER_NOT_READY);
    thread::sleep(Duration::from_secs(2));
    assert!(!ran.exists());
}

fn place_of(text: &str, word: &str) -> TextPlace {
    let found = |(line, text): (usize, &str)| Some((line, text.find(word)?));
    let (line, column) = text.lines().enumerate().find_map(found).unwrap();
    place(u32::try_from(line).unwrap(), u32::try_from(column).unwrap())
}

#[track_caller]
fn a_rename_from_both_files(files: &[(&str, &str)], paths: [&str; 2], names: [&str; 2]) {
    let text_of = |path: &str| files.iter().find(|file| file.0 == path).unwrap().1;
    let [old, new] = names;
    let mut expected = paths.map(|path| (PathBuf::from(path), text_of(path).replace(old, new)));
    expected.sort();
    for path in paths {
        let project = project(files, path);
        let renamed = project.renamed(place_of(text_of(path), old), new);
        assert_eq!(renamed, expected, "from {path}");
    }
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_renames_over_two_files_from_a_use_and_from_the_definition() {
    let definition = "pub fn sleep(ms: u64) {\n    drop(ms);\n}\n";
    let uses = "mod time;\n\nfn main() {\n    time::sleep(1); time::sleep(2);\n}\n";
    let files = [
        ("Cargo.toml", CARGO),
        ("src/time.rs", definition),
        ("src/main.rs", uses),
    ];
    a_rename_from_both_files(&files, ["src/main.rs", "src/time.rs"], ["sleep", "pause"]);
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_renames_over_two_files_from_a_use_and_from_the_definition() {
    let uses = "import { sleep } from \"./time\";\n\nsleep(1); sleep(2);\n";
    let files = [
        ("tsconfig.json", "{ \"include\": [\"src\"] }"),
        ("src/time.ts", TIME),
        ("src/net.ts", uses),
    ];
    a_rename_from_both_files(&files, ["src/net.ts", "src/time.ts"], ["sleep", "pause"]);
}
