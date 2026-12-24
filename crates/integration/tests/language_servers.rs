use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, is_alive, place, wait_until, write};
use tako_platform::sandbox::NoSandbox;
use tako_protocol::language_server::{
    LanguageServer, LanguageServerStartParams, MAX_TEXT_BYTES, RunIn, ServerState,
};
use tako_protocol::session::{
    ConfirmedWorktree, SessionDeleteParams, SessionDeleteResult, UncommittedChangesData,
};
use tako_protocol::types::ClientKind;
use tako_protocol::{CallError, code, method};
use tako_testkit::fake_language_server::{
    Behavior, CRASHES_ON_HOVER, CRASHES_WHEN_OPEN, LAST_WORDS, NEVER_ANSWERS,
};
use takod::Config;

const CODE: &str = "fn delay() {}\nfn main() { delay(); }\n";
const SCRIPT: &str = "function delay() {}\ndelay();\n";
const SOON: Duration = Duration::from_millis(500);
const A_MOMENT: Duration = Duration::from_millis(1200);

struct Setup {
    editor: Editor,
    repo: tempfile::TempDir,
    rust: PathBuf,
    typescript: PathBuf,
}

struct SlowGit {
    folder: tempfile::TempDir,
    program: PathBuf,
}

impl SlowGit {
    fn new() -> SlowGit {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("git");
        let script = format!(
            "#!/bin/sh\ncase \"$*\" in *--show-toplevel*)\n[ -e '{0}/slow' ] && touch '{0}/asked' && sleep 1;;\nesac\nexec git \"$@\"\n",
            folder.path().display()
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        SlowGit { folder, program }
    }

    fn slow_down(&self) {
        fs::write(self.folder.path().join("slow"), "").unwrap();
    }

    fn was_asked(&self) -> bool {
        self.folder.path().join("asked").exists()
    }
}

fn setup() -> Setup {
    setup_with(|_| {})
}

fn setup_with(change: impl FnOnce(&mut Config)) -> Setup {
    let repo = repo_with_readme("# api\n");
    write(repo.path(), "src/main.rs", CODE);
    write(repo.path(), "web/app.ts", SCRIPT);
    let fakes = Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    };
    Setup {
        editor: Editor::open_with(&fakes, repo.path(), change),
        rust: repo.path().join("src/main.rs"),
        typescript: repo.path().join("web/app.ts"),
        repo,
    }
}

impl Setup {
    fn run_rust(&self) {
        self.editor
            .choose(&self.rust, RunIn::Everywhere, RunIn::Off);
        self.editor.open_running(&self.rust);
    }

    fn run_typescript(&self) {
        self.editor
            .choose(&self.typescript, RunIn::Everywhere, RunIn::Off);
        self.editor.open_running(&self.typescript);
    }

    fn rust_process(&self) -> Value {
        self.editor.rust.starts().last().unwrap()["process"].clone()
    }

    fn hover_rust(&self) -> Result<Option<String>, CallError> {
        self.editor.hover(&self.rust, 1, place(0, 4))
    }

    fn delete(&self, discard: &[ConfirmedWorktree]) -> Result<SessionDeleteResult, CallError> {
        self.editor.app().delete_session(&SessionDeleteParams {
            session: self.editor.arms.session.clone(),
            discard: discard.to_vec(),
            delete_anyway: Vec::new(),
            end_terminals: Vec::new(),
        })
    }
}

#[test]
fn a_crash_starts_the_server_again_with_the_open_texts() {
    let setup = setup();
    write(setup.repo.path(), "src/crash.rs", CRASHES_ON_HOVER);
    let crash = setup.repo.path().join("src/crash.rs");
    setup.run_rust();
    setup.editor.open_text(&crash);
    let error = rpc_error(setup.editor.hover(&crash, 1, place(0, 2)));
    assert_eq!(error.code, code::LANGUAGE_SERVER_NOT_READY);
    setup.editor.next_state(ServerState::Starting);
    setup.editor.next_state(ServerState::Running);
    assert_eq!(setup.hover_rust().unwrap().unwrap(), "hover delay");
    assert_eq!(setup.editor.rust.starts().len(), 2);
}

#[test]
fn a_second_crash_shows_the_last_line_until_you_try_again() {
    let setup = setup();
    write(setup.repo.path(), "src/crash.rs", CRASHES_WHEN_OPEN);
    let crash = setup.repo.path().join("src/crash.rs");
    setup
        .editor
        .choose(&setup.rust, RunIn::YourFolder, RunIn::Off);
    setup.editor.open_text(&crash);
    let failed = setup.editor.next_state(ServerState::Failed);
    assert_eq!(failed.reason.as_deref(), Some(LAST_WORDS));
    assert_eq!(setup.editor.rust.starts().len(), 2);
    let opened = setup.editor.open_text(&setup.rust);
    assert_eq!(opened.state, ServerState::Failed);
    let error = rpc_error(setup.hover_rust());
    let shown: LanguageServer = error.data_as().unwrap();
    assert_eq!(shown.reason.as_deref(), Some(LAST_WORDS));
    assert_eq!(setup.editor.rust.starts().len(), 2);

    setup.editor.app().close_text(&crash).unwrap();
    let again = setup
        .editor
        .app()
        .start_language_server(&LanguageServerStartParams {
            worktree: opened.worktree,
            language: opened.language,
        })
        .unwrap();
    assert_eq!(again.state, ServerState::Starting);
    setup.editor.next_state(ServerState::Running);
    assert_eq!(setup.hover_rust().unwrap().unwrap(), "hover delay");
}

#[test]
fn a_server_you_dont_use_stops_and_the_next_request_starts_it() {
    let setup = setup_with(|config| config.language_servers.unused = SOON);
    setup.run_rust();
    let process = setup.rust_process();
    setup.editor.next_state(ServerState::Stopped);
    wait_until("the server is gone", || !is_alive(&process));
    assert_eq!(setup.hover_rust().unwrap().unwrap(), "hover delay");
    assert_eq!(setup.editor.rust.starts().len(), 2);
}

#[test]
fn a_request_waits_while_the_server_reads_the_repo() {
    let setup = setup();
    let slow = Behavior {
        reads_the_repo_for_ms: 700,
        ..Behavior::default()
    };
    setup.editor.rust.behave(&slow).unwrap();
    setup.editor.open_text(&setup.rust);
    let shown = setup
        .editor
        .choose(&setup.rust, RunIn::YourFolder, RunIn::Off);
    assert_eq!(shown.state, ServerState::Starting);
    assert_eq!(setup.hover_rust().unwrap().unwrap(), "hover delay");
}

#[test]
fn a_request_with_no_answer_ends_after_the_limit() {
    let setup = setup_with(|config| config.language_servers.answer = SOON);
    write(setup.repo.path(), "src/slow.rs", NEVER_ANSWERS);
    let slow = setup.repo.path().join("src/slow.rs");
    setup
        .editor
        .choose(&setup.rust, RunIn::YourFolder, RunIn::Off);
    setup.editor.open_running(&slow);
    let error = rpc_error(setup.editor.hover(&slow, 1, place(0, 2)));
    let shown: LanguageServer = error.data_as().unwrap();
    assert_eq!(shown.state, ServerState::Running);
}

#[test]
fn quitting_the_app_stops_every_server_after_a_wait() {
    let setup = setup_with(|config| config.language_servers.without_an_app = SOON);
    setup.run_rust();
    let process = setup.rust_process();
    let Setup { editor, .. } = setup;
    let (rust, takod) = (editor.rust, editor.arms.takod);
    drop(editor.arms.app);
    wait_until("the server is gone", || !is_alive(&process));
    assert_eq!(rust.received("shutdown").len(), 1);
    drop(takod);
}

#[test]
fn an_app_that_comes_back_in_time_keeps_the_server() {
    let setup = setup_with(|config| config.language_servers.without_an_app = SOON);
    setup.run_rust();
    let process = setup.rust_process();
    let Setup { editor, .. } = setup;
    drop(editor.arms.app);
    let _app = editor.arms.takod.connect_as(ClientKind::App);
    thread::sleep(A_MOMENT);
    assert!(is_alive(&process));
}

#[test]
fn takod_takes_its_servers_with_it() {
    let setup = setup();
    setup.run_rust();
    let process = setup.rust_process();
    drop(setup.editor.arms);
    assert!(!is_alive(&process));
}

#[test]
fn only_a_delete_that_goes_on_stops_the_servers_of_a_session() {
    let setup = setup();
    let worktree = setup.editor.worktree_of_a_new_arm();
    write(&worktree, "src/main.rs", CODE);
    setup.run_rust();
    let in_your_folder = setup.rust_process();
    setup.editor.open_running(&worktree.join("src/main.rs"));
    let in_the_worktree = setup.rust_process();

    let refused = rpc_error(setup.delete(&[]));
    assert_eq!(refused.code, code::UNCOMMITTED_CHANGES);
    assert!(is_alive(&in_your_folder) && is_alive(&in_the_worktree));
    let data: UncommittedChangesData = refused.data_as().unwrap();
    let confirmed: Vec<ConfirmedWorktree> = data
        .worktrees
        .iter()
        .map(|asked| ConfirmedWorktree {
            worktree: asked.worktree.clone(),
            revision: asked.revision,
        })
        .collect();
    setup.delete(&confirmed).unwrap();
    assert!(!is_alive(&in_the_worktree));
    assert!(!worktree.exists());
}

#[test]
fn a_third_rust_server_stops_the_one_unused_for_longest() {
    let setup = setup();
    setup.run_rust();
    let first = setup.rust_process();
    for _ in 0..2 {
        let worktree = setup.editor.worktree_of_a_new_arm();
        write(&worktree, "src/main.rs", CODE);
        setup.editor.open_running(&worktree.join("src/main.rs"));
    }
    assert!(!is_alive(&first));
    assert_eq!(setup.editor.rust.starts().len(), 3);
}

#[test]
fn each_worktree_keeps_its_own_definition_after_a_fifth_server() {
    let setup = setup();
    let worktrees: Vec<PathBuf> = (0..4)
        .map(|_| setup.editor.worktree_of_a_new_arm())
        .collect();
    let files: Vec<PathBuf> = worktrees
        .iter()
        .enumerate()
        .map(|(index, worktree)| {
            let text = "\n".repeat(index) + SCRIPT;
            write(worktree, "web/app.ts", &text);
            worktree.join("web/app.ts")
        })
        .collect();
    setup
        .editor
        .choose(&setup.typescript, RunIn::Everywhere, RunIn::Off);
    for file in &files {
        setup.editor.open_running(file);
    }
    let first = setup.editor.typescript.starts()[0]["process"].clone();
    let definition = |index: usize, version, call_line, line| {
        let found = setup
            .editor
            .definition(&files[index], version, place(call_line, 1))
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path, files[index]);
        assert_eq!(found[0].at, place(line, 9));
    };
    definition(0, 1, 1, 0);
    for (index, line) in [(1, 1), (2, 2), (3, 3)] {
        definition(index, 1, line + 1, line);
    }

    setup.editor.open_running(&setup.typescript);
    assert_eq!(setup.editor.typescript.starts().len(), 5);
    assert!(!is_alive(&first));
    definition(1, 1, 2, 1);

    setup.editor.edit(&files[0], 2, (0, 0, "\n\n\n")).unwrap();
    definition(0, 2, 4, 3);
    definition(1, 1, 2, 1);
    let starts = setup.editor.typescript.starts();
    assert_eq!(starts.len(), 6);
    let again = fs::canonicalize(&worktrees[0]).unwrap();
    assert_eq!(starts[5]["params"]["folder"], again.to_str().unwrap());
}

#[test]
fn a_file_you_open_during_a_check_of_your_choice_starts_the_server() {
    let slow_git = SlowGit::new();
    let setup = setup_with(|config| config.git.clone_from(&slow_git.program));
    let digest = setup.editor.choices(&setup.typescript).digest;
    slow_git.slow_down();
    thread::scope(|scope| {
        let choosing = scope.spawn(|| {
            setup
                .editor
                .choose_with(&setup.typescript, RunIn::Everywhere, RunIn::Off, digest)
                .unwrap()
        });
        wait_until("tako checks the folder", || slow_git.was_asked());
        let opened = setup.editor.open_text(&setup.typescript);
        assert_eq!(opened.state, ServerState::Starting);
        choosing.join().unwrap();
    });
    setup.editor.next_state(ServerState::Running);
}

#[test]
fn typescript_gets_its_settings_and_the_files_that_change() {
    let setup = setup();
    setup.run_typescript();
    wait_until("the server got its settings", || {
        setup.editor.typescript.received("response").len() == 2
    });
    let settings = setup.editor.typescript.received("response")[0]["params"].clone();
    let acquisition = &settings[0]["tsserver"]["automaticTypeAcquisition"];
    assert_eq!(acquisition["enabled"], false);
    write(setup.repo.path(), "web/other.ts", SCRIPT);
    let method = "workspace/didChangeWatchedFiles";
    wait_until("the server heard of the new file", || {
        !setup.editor.typescript.received(method).is_empty()
    });
    let changed = setup.editor.typescript.received(method)[0]["params"]["changes"][0].clone();
    assert!(changed["uri"].as_str().unwrap().ends_with("/web/other.ts"));
}

#[test]
fn a_text_that_is_too_big_is_refused() {
    let setup = setup();
    write(
        setup.repo.path(),
        "src/big.rs",
        &"a".repeat(MAX_TEXT_BYTES + 1),
    );
    let big = setup.repo.path().join("src/big.rs");
    let error = rpc_error(setup.editor.try_open(&big, 1));
    assert_eq!(error.code, code::INVALID_PARAMS);
}

#[test]
fn typescript_problems_show_for_your_unsaved_text() {
    let setup = setup();
    setup.run_typescript();
    assert!(setup.editor.next_problems().problems.is_empty());
    let end = SCRIPT.len();
    for (version, edit) in [(2, (end, end, "a_prob")), (3, (end + 6, end + 6, "lem\n"))] {
        setup.editor.edit(&setup.typescript, version, edit).unwrap();
    }
    let found = setup.editor.next_problems();
    assert_eq!((found.path, found.version), (setup.typescript, Some(3)));
    assert_eq!(found.problems.len(), 1);
    assert_eq!(found.problems[0].start, place(2, 0));
}

#[test]
fn takod_asks_for_typescript_problems_again_after_another_file_changes() {
    let setup = setup();
    setup.run_typescript();
    setup.editor.next_problems();
    write(setup.repo.path(), "web/other.ts", SCRIPT);
    let again = setup.editor.next_problems();
    assert_eq!((again.path, again.version), (setup.typescript, Some(1)));
}

#[test]
fn a_closed_text_answers_nothing_and_shows_no_problems() {
    let setup = setup();
    setup.run_rust();
    setup.editor.next_problems();
    setup.editor.app().close_text(&setup.rust).unwrap();
    assert_eq!(rpc_error(setup.hover_rust()).code, code::NOT_FOUND);
    wait_until("the server closed the text", || {
        setup.editor.rust.received("textDocument/didClose").len() == 1
    });
    let later = setup.editor.app().notifications().recv_timeout(SOON);
    let later = later.map(|notification| notification.method);
    assert_ne!(later.as_deref(), Ok(method::LANGUAGE_SERVER_PROBLEMS));
}

#[test]
fn a_server_stays_off_when_the_sandbox_is_missing() {
    let setup = setup_with(|config| config.sandbox = Arc::new(NoSandbox));
    setup
        .editor
        .choose(&setup.rust, RunIn::Everywhere, RunIn::Off);
    setup.editor.open_text(&setup.rust);
    let server = setup.editor.next_state(ServerState::Failed);
    let reason = server.reason.unwrap();
    assert_eq!(reason, "tako's sandbox isn't available.");
    assert_eq!(setup.editor.rust.starts().len(), 0);
}

#[test]
fn a_repos_cargo_folder_goes_with_its_last_session() {
    let setup = setup();
    setup.run_rust();
    let folders = setup.editor.home().join("cargo/local");
    let only = fs::read_dir(&folders).unwrap().next().unwrap().unwrap();
    assert!(only.path().join("registry").is_dir());
    let process = setup.rust_process();
    setup.delete(&[]).unwrap();
    assert!(!only.path().exists());
    assert!(!is_alive(&process));
}
