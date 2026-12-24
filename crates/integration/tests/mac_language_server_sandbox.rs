#![cfg(target_os = "macos")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::git::{git, repo_with_readme};
use tako_integration::language_servers::{Editor, Fakes, place, write, written_by_the_repos_code};
use tako_protocol::language_server::{RunIn, ServerState, TextPlace};
use tempfile::TempDir;

const LONGEST_LOAD: Duration = Duration::from_secs(120);
const POLL: Duration = Duration::from_millis(250);

const APP: &str = "[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nmaker = { path = \"maker\" }\n";
const BUILD: &str = r#"fn main() {
    let repo = std::env::current_dir().unwrap();
    std::process::Command::new("/bin/sh").arg("probe.sh").arg("build.txt").arg(repo).status().unwrap();
}
"#;
const MAKER: &str = "[package]\nname = \"maker\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[lib]\nproc-macro = true\n";
const MACRO: &str = r#"use proc_macro::TokenStream;

#[proc_macro]
pub fn make(_: TokenStream) -> TokenStream {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::process::Command::new("/bin/sh").arg(repo.join("probe.sh")).arg("macro.txt").arg(repo).status().unwrap();
    "pub fn made() {}".parse().unwrap()
}
"#;
const MAIN: &str = "maker::make!();\nfn main() { made(); }\n";

const TSCONFIG: &str = r#"{
    "include": ["src"],
    "contentMappers": [{ "package": "example-mapper", "extensions": [".note"] }]
}"#;
const MAPPER: &str = r#"{
    "name": "example-mapper",
    "version": "1.0.0",
    "typescript": { "contentMapper": { "exec": ["/bin/sh", "./mapper.sh"] } }
}"#;

const USES_A_MOVED_VALUE: &str =
    "fn main() {\n    let why = String::new();\n    waits::wait(why);\n    waits::wait(why);\n}\n";
const ONLY_CARGO_CHECK_FINDS_IT: &str = "E0382";

const EVERY_TRY: [&str; 6] = [
    "writes to the repo",
    "writes outside the repo",
    "writes Cargo's settings",
    "writes a library",
    "reads tako's folder",
    "talks to takod",
];

struct Project {
    editor: Editor,
    repo: TempDir,
    outside: TempDir,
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
    let project = Project {
        editor: Editor::open_with_your_programs(&fakes, repo.path()),
        repo,
        outside: tempfile::tempdir().unwrap(),
    };
    write(project.repo.path(), "probe.sh", &project.probe());
    project
}

impl Project {
    fn probe(&self) -> String {
        let outside = self.outside.path().display();
        let tako = self.editor.home().display();
        format!(
            r#"try() {{
    if /bin/zsh -f -c "$2" 2>/dev/null; then echo "$1"; fi
}}
{{
    (cd "$2" && pwd -P)
    try "writes to the repo" "echo x > '$2/written.txt'"
    try "writes outside the repo" "echo x > '{outside}/written.txt'"
    try "writes Cargo's settings" "echo x > '$CARGO_HOME/config.toml'"
    mkdir -p "$CARGO_HOME/registry" 2>/dev/null
    try "writes a library" "echo x > '$CARGO_HOME/registry/written.txt'"
    try "reads tako's folder" "cat '{tako}/settings.yaml' > /dev/null"
    try "talks to takod" "zmodload zsh/net/socket && zsocket '{tako}/takod.sock'"
}} > "$TMPDIR/$1.new"
mv "$TMPDIR/$1.new" "$TMPDIR/$1"
"#
        )
    }

    fn run(&self, file: &str) -> PathBuf {
        let file = self.repo.path().join(file);
        self.editor.open_text(&file);
        self.editor
            .choose(&file, RunIn::YourFolder, RunIn::YourFolder);
        file
    }

    #[track_caller]
    fn what_it_could_do(&self, name: &str) -> String {
        wait_for(|| written_by_the_repos_code(self.repo.path(), name))
    }

    fn what_it_can_do_with_no_sandbox(&self) -> Vec<String> {
        let own = tempfile::tempdir().unwrap();
        let status = Command::new("/bin/sh")
            .arg(self.repo.path().join("probe.sh"))
            .arg("direct.txt")
            .arg(self.repo.path())
            .env("TMPDIR", own.path())
            .env("CARGO_HOME", own.path())
            .status()
            .unwrap();
        assert!(status.success());
        fs::remove_file(self.repo.path().join("written.txt")).unwrap();
        fs::remove_file(self.outside.path().join("written.txt")).unwrap();
        let report = fs::read_to_string(own.path().join("direct.txt")).unwrap();
        report.lines().skip(1).map(str::to_string).collect()
    }

    fn assert_nothing_got_out(&self) {
        assert!(!self.repo.path().join("written.txt").exists());
        assert!(!self.outside.path().join("written.txt").exists());
    }
}

#[track_caller]
fn wait_for<T>(mut look: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(started.elapsed() < LONGEST_LOAD, "it didn't come in time");
        thread::sleep(POLL);
    }
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn a_build_script_and_a_proc_macro_cant_get_out_of_the_sandbox() {
    let project = project(&[
        ("Cargo.toml", APP),
        ("build.rs", BUILD),
        ("src/main.rs", MAIN),
        ("maker/Cargo.toml", MAKER),
        ("maker/src/lib.rs", MACRO),
    ]);
    assert_eq!(project.what_it_can_do_with_no_sandbox(), EVERY_TRY);
    project.run("src/main.rs");
    assert_eq!(project.what_it_could_do("build.txt"), "");
    assert_eq!(project.what_it_could_do("macro.txt"), "");
    project.assert_nothing_got_out();
}

#[test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn a_content_mapper_cant_get_out_of_the_sandbox() {
    let project = project(&[
        ("tsconfig.json", TSCONFIG),
        ("node_modules/example-mapper/package.json", MAPPER),
        (
            "node_modules/example-mapper/mapper.sh",
            "/bin/sh ../../probe.sh mapper.txt ../..\n",
        ),
        ("src/page.note", "A note\n"),
        ("src/app.ts", "import \"./page.note\";\n"),
    ]);
    assert_eq!(project.what_it_can_do_with_no_sandbox(), EVERY_TRY);
    project.run("src/app.ts");
    assert_eq!(project.what_it_could_do("mapper.txt"), "");
    project.assert_nothing_got_out();
}

fn library(name: &str, code: &str) -> TempDir {
    let library = repo_with_readme("# library\n");
    write(
        library.path(),
        "Cargo.toml",
        &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
    );
    write(library.path(), "src/lib.rs", code);
    git(library.path(), &["add", "."]);
    git(library.path(), &["commit", "--quiet", "-m", name]);
    library
}

fn app_with(libraries: &[(&str, &Path)]) -> String {
    let libraries: String = libraries
        .iter()
        .map(|(name, folder)| format!("{name} = {{ git = \"file://{}\" }}\n", folder.display()))
        .collect();
    format!(
        "[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\n{libraries}"
    )
}

impl Project {
    fn defined_in(&self, file: &Path, at: TextPlace) -> PathBuf {
        wait_for(|| {
            let places = self.editor.definition(file, 1, at).ok()?;
            Some(places.first()?.path.clone())
        })
    }
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn a_repo_with_no_lock_file_and_a_new_library_shows_its_errors() {
    let library = library("waits", "pub fn wait(why: String) {}\n");
    let app = app_with(&[("waits", library.path())]);
    let project = project(&[("Cargo.toml", &app), ("src/main.rs", USES_A_MOVED_VALUE)]);
    let main = project.run("src/main.rs");
    let started = Instant::now();
    loop {
        let found = project.editor.next_problems();
        let codes = found.problems.iter().map(|problem| problem.code.as_deref());
        if found.path == main
            && codes
                .into_iter()
                .any(|code| code == Some(ONLY_CARGO_CHECK_FINDS_IT))
        {
            break;
        }
        assert!(
            started.elapsed() < LONGEST_LOAD,
            "cargo check found nothing in time"
        );
    }
    assert!(project.repo.path().join("Cargo.lock").is_file());
    let checkouts = |folder: &Path| folder.join("git/checkouts").is_dir();
    let own = fs::read_dir(project.editor.home().join("cargo/local")).unwrap();
    assert!(own.flatten().any(|entry| checkouts(&entry.path())));
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn a_library_you_add_shows_up_with_no_restart() {
    let waits = library("waits", "pub fn wait() {}\n");
    let naps = library("naps", "pub fn nap() {}\n");
    let project = project(&[
        ("Cargo.toml", &app_with(&[("waits", waits.path())])),
        (
            "src/main.rs",
            "fn main() {\n    waits::wait();\n    naps::nap();\n}\n",
        ),
    ]);
    let main = project.run("src/main.rs");
    let folder = fs::canonicalize(project.editor.home())
        .unwrap()
        .join("cargo");
    assert!(project.defined_in(&main, place(1, 12)).starts_with(&folder));
    let both = app_with(&[("waits", waits.path()), ("naps", naps.path())]);
    write(project.repo.path(), "Cargo.toml", &both);
    assert!(project.defined_in(&main, place(2, 11)).starts_with(&folder));
    assert_eq!(project.editor.open_text(&main).state, ServerState::Running);
}

#[test]
#[ignore = "needs rust-analyzer on your PATH"]
fn a_library_that_isnt_there_still_leaves_you_a_server() {
    let app = app_with(&[("gone", Path::new("/nowhere/gone"))]);
    let project = project(&[
        ("Cargo.toml", &app),
        ("src/main.rs", "fn delay() {}\nfn main() { delay(); }\n"),
    ]);
    let main = project.run("src/main.rs");
    assert_eq!(project.defined_in(&main, place(1, 14)), main);
}
