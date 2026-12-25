use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use tako_integration::arms::rpc_error;
use tako_integration::git::{git, new_repo};
use tako_integration::language_servers::{Editor, Fakes, place, wait_until, write};
use tako_protocol::code;
use tako_protocol::language_server::{RunIn, ServerState};
use tako_protocol::session::SessionDeleteParams;
use tako_testkit::TempHome;

const CODE: &str = "// 🐙 é\nfn delay() {}\nfn main() {\n    /* é */ delay();\n}\n";
const MANIFEST: &str = "[package]\nname = \"course\"\n";
const MCP_FILE: &str = ".agents/mcp.json";
const REMOTE: &str = "https://github.com/acme/course.git";

fn fakes() -> Fakes<'static> {
    Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    }
}

struct Course {
    editor: Editor,
    folder: tempfile::TempDir,
    code: PathBuf,
}

fn course(folder: tempfile::TempDir, code: &str) -> Course {
    write(folder.path(), code, CODE);
    let code = folder.path().join(code);
    Course {
        editor: Editor::open(&fakes(), folder.path()),
        folder,
        code,
    }
}

fn cargo_course() -> Course {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "Cargo.toml", MANIFEST);
    course(folder, "src/main.rs")
}

fn linked_projects(settings: &Value) -> Vec<String> {
    let linked = settings["linkedProjects"].as_array();
    let name = |path: &Value| {
        let path = Path::new(path.as_str().unwrap());
        path.file_name().unwrap().display().to_string()
    };
    linked.into_iter().flatten().map(name).collect()
}

impl Course {
    fn run(&self) {
        self.editor.open_text(&self.code);
        let shown = self
            .editor
            .choose(&self.code, RunIn::YourFolder, RunIn::Off);
        assert_eq!(shown.state, ServerState::Starting);
        self.editor.next_state(ServerState::Running);
    }

    fn finds_a_definition(&self) {
        let found = self.editor.definition(&self.code, 1, place(3, 13)).unwrap();
        assert_eq!((&found[0].path, found[0].at), (&self.code, place(1, 3)));
    }

    fn commit(&self) {
        git(self.folder.path(), &["add", "."]);
        git(self.folder.path(), &["commit", "--quiet", "-m", "First"]);
    }

    fn answers(&self) -> (bool, Option<RunIn>) {
        let choices = self.editor.choices(&self.code);
        (choices.has_repo, choices.run_in)
    }

    fn linked_at_the_start(&self) -> Vec<String> {
        let started = self.editor.rust.received("initialize");
        linked_projects(&started.last().unwrap()["params"]["initializationOptions"])
    }

    fn cargo_folders(&self, host: &str) -> usize {
        let folders = self.editor.home().join("cargo").join(host);
        fs::read_dir(folders).map_or(0, Iterator::count)
    }
}

#[test]
fn a_server_runs_in_a_folder_with_no_git() {
    let course = cargo_course();
    let opened = course.editor.open_text(&course.code);
    assert_eq!((opened.state, opened.reason), (ServerState::Ask, None));
    assert_eq!(course.answers(), (false, None));
    course.run();
    course.finds_a_definition();
    assert_eq!(course.answers(), (false, Some(RunIn::YourFolder)));
}

#[test]
fn a_server_runs_in_a_repo_with_no_commit() {
    let course = course(new_repo(), "a.rs");
    assert_eq!(course.answers(), (false, None));
    course.run();
    course.finds_a_definition();
}

#[test]
fn a_cargo_config_above_the_folder_counts_and_its_programs_need_your_yes() {
    let above = tempfile::tempdir().unwrap();
    let config = fs::canonicalize(above.path())
        .unwrap()
        .join(".cargo/config.toml");
    write(above.path(), ".cargo/config.toml", "");
    write(above.path(), "course/Cargo.toml", MANIFEST);
    write(above.path(), "course/src/main.rs", CODE);
    let folder = above.path().join("course");
    let code = folder.join("src/main.rs");
    let editor = Editor::open(&fakes(), &folder);
    editor.open_text(&code);
    assert_eq!(editor.choices(&code).program_files[0].path, config);
    editor.choose(&code, RunIn::YourFolder, RunIn::Off);
    editor.next_state(ServerState::Running);

    let runs_the_course = "[build]\nrustc = \"course/tool\"\n";
    write(above.path(), ".cargo/config.toml", runs_the_course);
    let off = editor.next_state(ServerState::Off);
    assert_eq!(off.reason.as_deref(), Some("repo_program"));
    assert_eq!(off.file.as_ref(), Some(&config));
    let still_off = editor.choose(&code, RunIn::YourFolder, RunIn::Off);
    assert_eq!(still_off.state, ServerState::Off);
    let allowed = editor.choose(&code, RunIn::YourFolder, RunIn::YourFolder);
    assert_eq!(allowed.state, ServerState::Starting);
}

#[test]
fn a_program_file_outside_a_plain_folder_says_folder() {
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "rust-toolchain", "stable");
    let course = cargo_course();
    let link = course.folder.path().join("rust-toolchain");
    symlink(outside.path().join("rust-toolchain"), link).unwrap();
    let choices = course.editor.choices(&course.code);
    let problem = choices.program_files[0].problem.as_deref();
    assert_eq!(problem, Some("This file is outside the folder."));
}

#[test]
fn a_folder_with_no_repo_has_no_answer_for_worktrees() {
    let course = cargo_course();
    let choose = |run_in, repo_code| {
        let digest = course.editor.choices(&course.code).digest;
        course
            .editor
            .choose_with(&course.code, run_in, repo_code, digest)
    };
    let refused = rpc_error(choose(RunIn::Everywhere, RunIn::Off));
    assert_eq!(refused.code, code::INVALID_PARAMS);
    assert_eq!(course.answers(), (false, None));
    assert!(choose(RunIn::YourFolder, RunIn::YourFolder).is_ok());
}

#[test]
fn agent_config_keeps_the_server_off_until_you_trust_the_folder() {
    let folder = tempfile::tempdir().unwrap();
    let server = json!({"mcpServers": {"postgres": {"command": "postgres-mcp"}}});
    write(folder.path(), MCP_FILE, &server.to_string());
    let course = course(folder, "a.rs");
    course
        .editor
        .choose(&course.code, RunIn::YourFolder, RunIn::Off);
    let opened = course.editor.open_text(&course.code);
    assert_eq!(opened.reason.as_deref(), Some("untrusted"));
    assert!(course.editor.rust.starts().is_empty());
    let app = course.editor.app();
    let trust = app.get_repo_trust(course.folder.path()).unwrap();
    assert!(trust.repo.is_some_and(|repo| repo.is_a_folder()));
    app.set_repo_trust(course.folder.path(), &trust.digest)
        .unwrap();
    course.editor.next_state(ServerState::Running);
}

#[test]
fn your_choice_stays_after_a_restart_and_after_the_first_commit() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "a.rs", CODE);
    let code = folder.path().join("a.rs");
    let home = Arc::new(TempHome::new());
    let open = || Editor::open_in_home(Arc::clone(&home), &fakes(), folder.path(), |_| {});
    let first = open();
    first.choose(&code, RunIn::YourFolder, RunIn::Off);
    first.open_running(&code);
    drop(first);

    let course = Course {
        editor: open(),
        code,
        folder,
    };
    assert_eq!(course.answers(), (false, Some(RunIn::YourFolder)));
    course.editor.open_running(&course.code);
    course.finds_a_definition();

    git(course.folder.path(), &["init", "--quiet"]);
    course.commit();
    assert_eq!(course.answers(), (true, Some(RunIn::YourFolder)));
    course.editor.open_running(&course.code);
    course.finds_a_definition();
}

#[test]
fn a_server_starts_after_the_first_commit_with_no_restart() {
    let course = course(new_repo(), "a.rs");
    assert_eq!(course.answers(), (false, None));
    course.editor.open_text(&course.code);
    course.commit();
    assert_eq!(course.answers(), (true, None));
    course.run();
    course.finds_a_definition();
}

#[test]
fn a_repo_with_a_remote_asks_again_after_the_first_commit() {
    let course = course(new_repo(), "a.rs");
    course.run();
    git(course.folder.path(), &["remote", "add", "origin", REMOTE]);
    course.commit();
    assert_eq!(course.answers(), (true, None));
}

#[test]
fn a_deleted_session_takes_the_folders_libraries_with_it() {
    let course = cargo_course();
    course.run();
    assert_eq!(course.cargo_folders("folder"), 1);
    let deleted = SessionDeleteParams {
        session: course.editor.arms.session.clone(),
        discard: Vec::new(),
        delete_anyway: Vec::new(),
        end_terminals: Vec::new(),
    };
    course.editor.app().delete_session(&deleted).unwrap();
    wait_until("the Cargo folder goes", || {
        course.cargo_folders("folder") == 0
    });
}

#[test]
fn rust_analyzer_gets_a_file_with_no_project_by_its_path() {
    let alone = course(tempfile::tempdir().unwrap(), "a.rs");
    alone.run();
    assert_eq!(alone.linked_at_the_start(), ["a.rs"]);
    let in_a_project = cargo_course();
    in_a_project.run();
    assert!(in_a_project.linked_at_the_start().is_empty());
}

#[test]
fn a_project_deep_in_the_folder_is_linked_when_you_open_its_file() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "server/Cargo.toml", MANIFEST);
    write(folder.path(), "week-1/api/Cargo.toml", MANIFEST);
    write(folder.path(), "week-1/api/src/lib.rs", CODE);
    write(folder.path(), "week-1/api/src/main.rs", CODE);
    let mut course = course(folder, "server/src/main.rs");
    course.run();
    assert!(course.linked_at_the_start().is_empty());

    course.code = course.folder.path().join("week-1/api/src/main.rs");
    course.editor.open_text(&course.code);
    wait_until("rust-analyzer starts with the project", || {
        course.editor.rust.starts().len() == 2
    });
    course.editor.next_state(ServerState::Running);
    assert_eq!(course.linked_at_the_start(), ["Cargo.toml", "Cargo.toml"]);

    let next_file = course.folder.path().join("week-1/api/src/lib.rs");
    course.editor.open_text(&next_file);
    let found = course.editor.definition(&next_file, 1, place(3, 13));
    assert!(!found.unwrap().is_empty());
    assert_eq!(course.editor.rust.starts().len(), 2);
}

#[test]
fn a_file_you_open_later_is_linked_with_no_new_start() {
    let folder = tempfile::tempdir().unwrap();
    write(folder.path(), "server/Cargo.toml", MANIFEST);
    write(folder.path(), "week-1/a.rs", CODE);
    let course = course(folder, "server/src/main.rs");
    course.run();
    assert!(course.linked_at_the_start().is_empty());
    let method = "workspace/didChangeConfiguration";
    let hears = || course.editor.rust.received(method).len();
    let before = hears();
    let alone = course.folder.path().join("week-1/a.rs");
    course.editor.open_text(&alone);
    wait_until("rust-analyzer hears about the file", || hears() > before);
    assert_eq!(course.editor.rust.starts().len(), 1);
}

#[test]
fn in_your_home_only_the_files_you_open_count() {
    let user_home = tempfile::tempdir().unwrap();
    write(user_home.path(), "course/Cargo.toml", MANIFEST);
    write(user_home.path(), "course/a.rs", CODE);
    write(
        user_home.path(),
        "other/rust-toolchain.toml",
        "[toolchain]\n",
    );
    let code = user_home.path().join("course/a.rs");
    let editor = Editor::open_with(&fakes(), user_home.path(), |config| {
        config.agent_env.user_home = Some(user_home.path().to_path_buf());
    });
    let course = Course {
        editor,
        code,
        folder: user_home,
    };
    course.run();
    course.finds_a_definition();
    assert_eq!(course.linked_at_the_start(), ["a.rs"]);
    assert_eq!(course.editor.choices(&course.code).program_files, []);
    assert_eq!(course.cargo_folders("folder"), 1);
}
