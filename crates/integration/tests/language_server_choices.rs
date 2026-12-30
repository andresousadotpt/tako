use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;

use serde_json::json;
use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, wait_until, write};
use tako_protocol::language_server::{
    LanguageServer, LanguageServerChoices, LanguageServerStartParams, RunIn, ServerState, Severity,
};
use tako_protocol::trust::LineChange;
use tako_protocol::{RpcError, code};
use takod::agents::env::PATH_MARK;

const CODE: &str = "// 🐙 é\nfn delay() {}\nfn main() {\n    /* é */ delay();\n}\n";
const TOOLCHAIN: &str = "rust-toolchain.toml";
const MCP_FILE: &str = ".agents/mcp.json";

struct Setup {
    editor: Editor,
    repo: tempfile::TempDir,
    code: PathBuf,
}

fn fakes() -> Fakes<'static> {
    Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    }
}

fn open_in(folder: &Path) -> Editor {
    Editor::open(&fakes(), folder)
}

fn setup(files: &[(&str, &str)]) -> Setup {
    let repo = repo_with_readme("# api\n");
    write(repo.path(), "src/main.rs", CODE);
    for (path, text) in files {
        write(repo.path(), path, text);
    }
    Setup {
        editor: open_in(repo.path()),
        code: repo.path().join("src/main.rs"),
        repo,
    }
}

impl Setup {
    fn choose(&self, run_in: RunIn, repo_code: RunIn) -> LanguageServer {
        self.editor.choose(&self.code, run_in, repo_code)
    }

    fn run(&self, repo_code: RunIn) {
        self.editor.open_text(&self.code);
        assert_eq!(
            self.choose(RunIn::YourFolder, repo_code).state,
            ServerState::Starting
        );
        self.editor.next_state(ServerState::Running);
    }

    fn starts(&self) -> usize {
        self.editor.rust.starts().len()
    }

    fn settings_folder(&self) -> PathBuf {
        let repos = self.editor.home().join("repos/local");
        fs::read_dir(repos).unwrap().next().unwrap().unwrap().path()
    }
}

fn shown_in(error: &RpcError) -> LanguageServer {
    assert_eq!(error.code, code::LANGUAGE_SERVER_NOT_READY);
    error.data_as().unwrap()
}

fn line_changes(choices: &LanguageServerChoices) -> Vec<LineChange> {
    let lines = choices.program_files[0].diff.iter();
    lines.map(|line| line.change).collect()
}

#[test]
fn nothing_starts_before_you_choose() {
    let setup = setup(&[]);
    let opened = setup.editor.open_text(&setup.code);
    assert_eq!(opened.state, ServerState::Ask);
    assert_eq!(opened.worktree, setup.repo.path());
    let error = rpc_error(setup.editor.hover(&setup.code, 1, place(1, 3)));
    assert_eq!(shown_in(&error).state, ServerState::Ask);
    let choices = setup.editor.choices(&setup.code);
    assert_eq!((choices.run_in, choices.repo_code), (None, None));
    assert!(setup.editor.rust.log().is_empty());
}

#[test]
fn a_chosen_server_answers_with_places_in_bytes() {
    let setup = setup(&[]);
    setup.run(RunIn::Off);
    let found = setup
        .editor
        .definition(&setup.code, 1, place(3, 13))
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, setup.code);
    assert_eq!(found[0].at, place(1, 3));
    let hover = setup.editor.hover(&setup.code, 1, place(3, 13)).unwrap();
    assert_eq!(hover, Some("hover delay".to_string()));
}

#[test]
fn the_repos_own_code_runs_only_when_you_chose_it() {
    let setup = setup(&[("Cargo.toml", "")]);
    setup.run(RunIn::Off);
    let sent = |index: usize| {
        let started = setup.editor.rust.received("initialize");
        started[index]["params"]["initializationOptions"].clone()
    };
    let off = json!({
        "cargo": { "buildScripts": { "enable": false }, "targetDir": false },
        "procMacro": { "enable": false },
        "checkOnSave": false,
        "cachePriming": { "enable": false },
        "workspace": { "symbol": { "search": { "kind": "all_symbols", "limit": 10_000 } } },
    });
    assert_eq!(sent(0), off);
    setup.editor.app().text_saved(&setup.code).unwrap();
    setup.editor.hover(&setup.code, 1, place(1, 3)).unwrap();
    assert!(
        setup
            .editor
            .rust
            .received("textDocument/didSave")
            .is_empty()
    );
    let shown = setup.choose(RunIn::YourFolder, RunIn::YourFolder);
    assert_eq!(
        (shown.state, shown.repo_code),
        (ServerState::Starting, true)
    );
    setup.editor.next_state(ServerState::Running);
    assert_eq!(sent(1)["checkOnSave"], true);
    setup.editor.app().text_saved(&setup.code).unwrap();
    setup.editor.hover(&setup.code, 1, place(1, 3)).unwrap();
    assert_eq!(setup.editor.rust.received("textDocument/didSave").len(), 1);
}

#[test]
fn edits_reach_the_server_and_problems_come_back() {
    let setup = setup(&[]);
    setup.run(RunIn::Off);
    let end = CODE.len();
    setup
        .editor
        .edit(&setup.code, 2, (end, end, "/* é */ a_problem\n"))
        .unwrap();
    let problems = loop {
        let published = setup.editor.next_problems();
        if published.version == Some(2) {
            break published.problems;
        }
    };
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].start, place(5, 9));
    assert_eq!(problems[0].end, place(5, 18));
    assert_eq!(problems[0].severity, Severity::Error);
    assert_eq!(problems[0].code.as_deref(), Some("2304"));
    setup.choose(RunIn::Off, RunIn::Off);
    let cleared = setup.editor.next_problems();
    assert!(cleared.problems.is_empty());
}

#[test]
fn a_check_of_the_repo_finds_problems_in_files_you_didnt_open() {
    let setup = setup(&[
        ("src/jobs.rs", "/* é */ a_problem\n"),
        ("src/fine.rs", "\n"),
    ]);
    let jobs = setup
        .repo
        .path()
        .join("src/jobs.rs")
        .canonicalize()
        .unwrap();
    setup.run(RunIn::YourFolder);
    setup.editor.next_problems();
    setup.editor.app().text_saved(&setup.code).unwrap();
    let found = setup.editor.next_problems();
    assert_eq!((&found.path, found.version), (&jobs, None));
    assert_eq!(found.problems.len(), 1);
    assert_eq!(found.problems[0].start, place(0, 9));
    setup.editor.open_text(&jobs);
    let opened = setup.editor.next_problems();
    assert_eq!((&opened.path, opened.problems.len()), (&jobs, 1));
    assert!(opened.version.is_some());
    setup.editor.app().close_text(&jobs).unwrap();
    setup.choose(RunIn::Off, RunIn::Off);
    let cleared = setup.editor.next_problems();
    assert_eq!((cleared.path, cleared.version), (jobs, None));
    assert_eq!(cleared.problems, []);
}

#[test]
fn a_repo_you_dont_trust_never_starts_a_server() {
    let server = r#"{"mcpServers": {"postgres": {"command": "postgres-mcp"}}}"#;
    let setup = setup(&[(MCP_FILE, server)]);
    setup.choose(RunIn::Everywhere, RunIn::Off);
    let opened = setup.editor.open_text(&setup.code);
    assert_eq!(opened.state, ServerState::Off);
    assert_eq!(opened.reason.as_deref(), Some("untrusted"));
    assert_eq!(setup.starts(), 0);
    let trust = setup
        .editor
        .app()
        .get_repo_trust(setup.repo.path())
        .unwrap();
    setup
        .editor
        .app()
        .set_repo_trust(setup.repo.path(), &trust.digest)
        .unwrap();
    setup.editor.next_state(ServerState::Running);
    write(setup.repo.path(), MCP_FILE, "{}");
    let stopped = setup.editor.next_state(ServerState::Off);
    assert_eq!(stopped.reason.as_deref(), Some("untrusted"));
}

#[test]
fn a_changed_program_file_stops_the_server_until_you_accept_it() {
    let setup = setup(&[(TOOLCHAIN, "[toolchain]\nchannel = \"1.92.0\"\n")]);
    let first = setup.editor.choices(&setup.code);
    assert_eq!(first.program_files.len(), 1);
    assert_eq!(first.program_files[0].path, Path::new(TOOLCHAIN));
    assert_eq!(first.program_files[0].diff.len(), 2);
    setup.run(RunIn::Off);
    let accepted = setup.editor.choices(&setup.code);
    assert_eq!(
        line_changes(&accepted),
        [LineChange::Same, LineChange::Same]
    );
    write(
        setup.repo.path(),
        TOOLCHAIN,
        "[toolchain]\nchannel = \"nightly\"\n",
    );
    let changed = setup.editor.next_state(ServerState::Changed);
    assert_eq!(changed.file.as_deref(), Some(Path::new(TOOLCHAIN)));
    assert_eq!(changed.reason, None);
    let old = setup.editor.choose_with(
        &setup.code,
        RunIn::YourFolder,
        RunIn::Off,
        first.digest.clone(),
    );
    assert_eq!(rpc_error(old).code, code::TRUST_CHANGED);
    let now = setup.editor.choices(&setup.code);
    let expected = [LineChange::Same, LineChange::Removed, LineChange::Added];
    assert_eq!(line_changes(&now), expected);
    assert_eq!(setup.starts(), 1);
    setup.choose(RunIn::YourFolder, RunIn::Off);
    setup.editor.next_state(ServerState::Running);
    assert_eq!(setup.starts(), 2);
}

#[test]
fn a_program_file_that_goes_back_starts_the_server_again() {
    let setup = setup(&[(TOOLCHAIN, "one")]);
    setup.run(RunIn::Off);
    write(setup.repo.path(), TOOLCHAIN, "two");
    setup.editor.next_state(ServerState::Changed);
    write(setup.repo.path(), TOOLCHAIN, "one");
    setup.editor.next_state(ServerState::Running);
}

#[test]
fn a_new_program_file_in_an_ignored_folder_stops_the_server() {
    let setup = setup(&[(".gitignore", "target/\n")]);
    setup.run(RunIn::Off);
    write(setup.repo.path(), "target/x/.cargo/config.toml", "");
    let changed = setup.editor.next_state(ServerState::Changed);
    assert_eq!(
        changed.file.as_deref(),
        Some(Path::new("target/x/.cargo/config.toml"))
    );
}

#[test]
fn a_program_file_tako_cant_show_keeps_the_server_off() {
    let setup = setup(&[(TOOLCHAIN, "one")]);
    fs::write(setup.repo.path().join(TOOLCHAIN), [0xff]).unwrap();
    setup.editor.open_text(&setup.code);
    let choices = setup.editor.choices(&setup.code);
    assert!(choices.program_files[0].problem.is_some());
    let shown = setup.choose(RunIn::YourFolder, RunIn::Off);
    assert_eq!(shown.state, ServerState::Changed);
    assert_eq!(setup.starts(), 0);
}

#[test]
fn a_rust_analyzer_toml_needs_the_repos_own_code() {
    let setup = setup(&[("rust-analyzer.toml", "checkOnSave = true\n")]);
    setup.editor.open_text(&setup.code);
    let shown = setup.choose(RunIn::YourFolder, RunIn::Off);
    assert_eq!(shown.state, ServerState::Off);
    assert_eq!(shown.reason.as_deref(), Some("rust_analyzer_toml"));
    assert_eq!(shown.file, Some(PathBuf::from("rust-analyzer.toml")));
    let shown = setup.choose(RunIn::YourFolder, RunIn::YourFolder);
    assert_eq!(shown.state, ServerState::Starting);
}

#[test]
fn a_program_from_the_repo_needs_the_repos_own_code() {
    let setup = setup(&[]);
    setup.run(RunIn::Off);
    write(
        setup.repo.path(),
        ".cargo/config.toml",
        "[build]\nrustc-wrapper = \"tools/wrapper\"\n",
    );
    let off = setup.editor.next_state(ServerState::Off);
    assert_eq!(off.reason.as_deref(), Some("repo_program"));
    assert_eq!(off.file, Some(PathBuf::from(".cargo/config.toml")));
    let choices = setup.editor.choices(&setup.code);
    let file = choices.first_that_needs_repo_code().unwrap();
    assert_eq!(Some(&file.path), off.file.as_ref());
    assert_eq!(file.diff.len(), 2);
    assert_eq!(file.repo_programs[0].name, "tools/wrapper");
    assert!(file.repo_programs[0].is_known);
    assert_eq!(
        setup.choose(RunIn::YourFolder, RunIn::Off).state,
        ServerState::Off
    );
    assert_eq!(setup.starts(), 1);
    let shown = setup.choose(RunIn::YourFolder, RunIn::YourFolder);
    assert_eq!(shown.state, ServerState::Starting);
    setup.editor.next_state(ServerState::Running);
}

#[test]
fn a_worktree_follows_its_own_choice_and_its_own_program_files() {
    let setup = setup(&[]);
    setup.run(RunIn::Off);
    let worktree = setup.editor.worktree_of_a_new_arm();
    write(&worktree, "src/main.rs", CODE);
    write(&worktree, TOOLCHAIN, "from an arm");
    let code = worktree.join("src/main.rs");
    let opened = setup.editor.open_text(&code);
    assert_eq!(opened.worktree, worktree);
    assert_eq!(opened.reason.as_deref(), Some("arms_worktree"));
    let digest = setup.editor.choices(&setup.code).digest;
    let from_your_folder = setup
        .editor
        .choose_with(&code, RunIn::Everywhere, RunIn::Off, digest);
    assert_eq!(rpc_error(from_your_folder).code, code::TRUST_CHANGED);
    setup.choose(RunIn::Everywhere, RunIn::Off);
    let changed = setup.editor.next_state(ServerState::Changed);
    assert_eq!(changed.worktree, worktree);
    let shown = setup.editor.choose(&code, RunIn::Everywhere, RunIn::Off);
    assert_eq!(shown.state, ServerState::Starting);
}

#[test]
fn repo_code_cant_be_wider_than_run_in() {
    let setup = setup(&[]);
    let digest = setup.editor.choices(&setup.code).digest;
    let wider = setup
        .editor
        .choose_with(&setup.code, RunIn::YourFolder, RunIn::Everywhere, digest);
    assert_eq!(rpc_error(wider).code, code::INVALID_PARAMS);
}

#[test]
fn a_choice_you_edit_by_hand_counts_at_once() {
    let setup = setup(&[]);
    setup.run(RunIn::Off);
    let settings = "language_servers:\n    rust:\n        run_in: off\n";
    fs::write(setup.settings_folder().join("settings.yaml"), settings).unwrap();
    let off = setup.editor.next_state(ServerState::Off);
    assert_eq!(off.reason.as_deref(), Some("your_choice"));
}

#[test]
fn a_choice_tako_cant_save_says_only_why() {
    let setup = setup(&[]);
    let digest = setup.editor.choices(&setup.code).digest;
    let repos = setup.editor.home().join("repos");
    fs::create_dir_all(&repos).unwrap();
    fs::set_permissions(&repos, Permissions::from_mode(0o555)).unwrap();
    let everywhere = RunIn::Everywhere;
    let refused = setup
        .editor
        .choose_with(&setup.code, everywhere, RunIn::Off, digest.clone());
    fs::set_permissions(&repos, Permissions::from_mode(0o755)).unwrap();
    assert_eq!(rpc_error(refused).message, "Permission denied");
    assert_eq!(setup.editor.choices(&setup.code).run_in, None);
    let saved = setup
        .editor
        .choose_with(&setup.code, everywhere, RunIn::Off, digest);
    assert!(saved.is_ok());
}

#[test]
fn a_changed_program_file_stays_off_when_tako_cant_save_your_answer() {
    let setup = setup(&[(TOOLCHAIN, "one")]);
    setup.run(RunIn::Off);
    write(setup.repo.path(), TOOLCHAIN, "two");
    setup.editor.next_state(ServerState::Changed);
    let digest = setup.editor.choices(&setup.code).digest;
    let settings_folder = setup.settings_folder();
    fs::set_permissions(&settings_folder, Permissions::from_mode(0o555)).unwrap();
    let accept = || {
        let digest = digest.clone();
        let editor = &setup.editor;
        editor.choose_with(&setup.code, RunIn::YourFolder, RunIn::Off, digest)
    };
    let refused = accept();
    fs::set_permissions(&settings_folder, Permissions::from_mode(0o755)).unwrap();
    assert_eq!(rpc_error(refused).message, "Permission denied");
    let still_changed = [LineChange::Removed, LineChange::Added];
    assert_eq!(
        line_changes(&setup.editor.choices(&setup.code)),
        still_changed
    );
    let opened = setup.editor.open_text(&setup.code);
    assert_eq!(opened.state, ServerState::Changed);
    assert_eq!(setup.starts(), 1);
    assert_eq!(accept().unwrap().state, ServerState::Starting);
}

#[test]
fn a_program_that_isnt_installed_says_how_to_install_it() {
    let setup = setup(&[]);
    let no_component = "#!/bin/sh\nexit 1\n";
    fs::write(setup.editor.bin.path().join("rust-analyzer"), no_component).unwrap();
    setup.editor.open_text(&setup.code);
    let first = setup.choose(RunIn::YourFolder, RunIn::Off);
    let shown = if first.is_being_looked_for() {
        setup.editor.next_state(ServerState::NotInstalled)
    } else {
        first
    };
    assert_eq!(shown.state, ServerState::NotInstalled);
    let install = "rustup component add rust-analyzer";
    assert_eq!(shown.install.as_deref(), Some(install));
}

#[test]
fn only_one_server_waits_for_a_slow_version() {
    let setup = setup(&[("web/app.ts", "let a = 1;\n")]);
    let bin = setup.editor.bin.path();
    let slow = format!(
        "#!/bin/sh\n: > {0}/asked\nuntil [ -e {0}/go ]; do /bin/sleep 0.05; done\nexit 1\n",
        bin.display()
    );
    fs::write(bin.join("rust-analyzer"), slow).unwrap();
    let typescript = setup.repo.path().join("web/app.ts");
    setup.editor.open_text(&setup.code);
    thread::scope(|threads| {
        let rust = threads.spawn(|| setup.choose(RunIn::YourFolder, RunIn::Off));
        wait_until("takod asks for the version", || bin.join("asked").exists());
        setup.editor.open_text(&typescript);
        let shown = setup
            .editor
            .choose(&typescript, RunIn::YourFolder, RunIn::Off);
        assert_eq!(shown.state, ServerState::Starting);
        setup.editor.next_state(ServerState::Running);
        let looking = rust.join().unwrap();
        assert!(looking.is_being_looked_for());
        fs::write(bin.join("go"), "").unwrap();
        let missing = setup.editor.next_state(ServerState::NotInstalled);
        assert!(missing.install.is_some());
    });
}

fn login_shell(folder: &Path, body: &str) -> PathBuf {
    let shell = folder.join("login-shell");
    fs::write(&shell, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&shell, Permissions::from_mode(0o755)).unwrap();
    shell
}

#[test]
fn a_program_is_found_once_your_shell_gives_its_path() {
    let repo = repo_with_readme("# api\n");
    write(repo.path(), "src/main.rs", CODE);
    let code = repo.path().join("src/main.rs");
    let your_folder = tempfile::tempdir().unwrap();
    let shell = login_shell(your_folder.path(), "exit 1");
    let editor = Editor::open_with(&fakes(), repo.path(), |config| {
        config.agent_env.launch_path = "/usr/bin:/bin".into();
        config.agent_env.shell = Some(shell);
    });
    editor.open_text(&code);
    let missing = editor.choose(&code, RunIn::YourFolder, RunIn::Off);
    assert!(missing.lacks_your_shells_path());
    assert_eq!(missing.install, None);
    let with_the_servers = format!(
        "echo '{PATH_MARK}{}:/usr/bin:/bin'",
        editor.bin.path().display()
    );
    login_shell(your_folder.path(), &with_the_servers);
    let again = LanguageServerStartParams {
        worktree: missing.worktree,
        language: missing.language,
    };
    let found = editor.app().start_language_server(&again).unwrap();
    assert_eq!(found.state, ServerState::Starting);
    editor.next_state(ServerState::Running);
}

#[test]
fn a_file_outside_the_session_is_refused() {
    let setup = setup(&[]);
    let other = repo_with_readme("# other\n");
    write(other.path(), "a.rs", CODE);
    let error = rpc_error(setup.editor.try_open(&other.path().join("a.rs"), 1));
    assert_eq!(error.code, code::NOT_FOUND);
    let error = rpc_error(setup.editor.hover(&setup.code, 1, place(0, 0)));
    assert_eq!(error.code, code::NOT_FOUND);
}

#[test]
fn an_edit_that_doesnt_fit_is_refused() {
    let setup = setup(&[]);
    setup.run(RunIn::Off);
    for (version, edit) in [(1, (0, 0, "a")), (2, (0, 9_999, "a"))] {
        let error = rpc_error(setup.editor.edit(&setup.code, version, edit));
        assert_eq!(error.code, code::INVALID_PARAMS);
    }
    let error = rpc_error(setup.editor.hover(&setup.code, 2, place(0, 0)));
    assert_eq!(error.code, code::INVALID_PARAMS);
    wait_until("the server has the text", || {
        !setup
            .editor
            .rust
            .received("textDocument/didOpen")
            .is_empty()
    });
    assert!(
        setup
            .editor
            .rust
            .received("textDocument/didChange")
            .is_empty()
    );
}
