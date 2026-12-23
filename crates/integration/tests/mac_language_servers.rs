#![cfg(target_os = "macos")]

use std::env;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, write};
use tako_protocol::language_server::{
    FilePlace, LanguageServerProblems, RunIn, ServerState, Severity, TextPlace,
};

const LONGEST_LOAD: Duration = Duration::from_secs(120);
const AFTER_THE_LOAD: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(250);
const RAN: &str = "ran.txt";

const CARGO: &str = "[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const BUILD: &str = "fn main() {\n    std::fs::write(\"ran.txt\", \"ran\").unwrap();\n}\n";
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
        "printf ran > ../../ran.txt\n",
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
    repo: tempfile::TempDir,
}

fn project(files: &[(&str, &str)]) -> Project {
    let repo = repo_with_readme("# example\n");
    for (path, text) in files {
        write(repo.path(), path, text);
    }
    let fakes = Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    };
    let editor = Editor::open_with(&fakes, repo.path(), |config| {
        config.agent_env.launch_path = env::var_os("PATH").unwrap_or_default();
    });
    Project { editor, repo }
}

impl Project {
    fn path(&self, path: &str) -> PathBuf {
        self.repo.path().join(path)
    }

    fn has_run_its_code(&self) -> bool {
        self.path(RAN).exists()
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

    fn problems_of(&self, version: i32) -> LanguageServerProblems {
        loop {
            let found = self.editor.next_problems();
            if found.version == version {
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
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_shows_the_problems_of_your_unsaved_text_and_of_other_files() {
    let project = project(&TYPESCRIPT);
    let tools = project.path("src/tools.ts");
    write(
        project.repo.path(),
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

    std::fs::write(&tools, "export function delay(_: string) {}\n").unwrap();
    assert_eq!(project.problems_of(2).problems, []);
}
