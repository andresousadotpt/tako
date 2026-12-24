use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, wait_until, write};
use tako_protocol::code;
use tako_protocol::language_server::{
    LanguageServerFindSymbolsParams, LanguageServerFoundSymbols, RunIn, ServerState, SymbolKind,
};
use tako_protocol::types::SessionId;
use tako_testkit::fake_language_server::{Behavior, NEVER_ANSWERS};
use takod::Config;

const RETRY: &str = "trait Retry {\n    fn retry_after();\n}\n";
const TIME: &str = "/* 🐙 */ fn with_retry() {}\nfn sleep() {}\n";
const NET: &str = "export function retry() {}\n";
const REPO_SYMBOLS: &str = "workspace/symbol";
const SOON: Duration = Duration::from_millis(500);

struct Setup {
    editor: Editor,
    repo: tempfile::TempDir,
}

fn setup() -> Setup {
    setup_with(|_| {})
}

fn setup_with(change: impl FnOnce(&mut Config)) -> Setup {
    let repo = repo_with_readme("# api\n");
    write(repo.path(), "src/retry.rs", RETRY);
    write(repo.path(), "src/time.rs", TIME);
    write(repo.path(), "web/net.ts", NET);
    let fakes = Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    };
    Setup {
        editor: Editor::open_with(&fakes, repo.path(), change),
        repo,
    }
}

impl Setup {
    fn path(&self, path: &str) -> PathBuf {
        self.repo.path().join(path)
    }

    fn run(&self, path: &str) -> PathBuf {
        let file = self.path(path);
        self.editor.choose(&file, RunIn::Everywhere, RunIn::Off);
        self.editor.open_running(&file);
        file
    }

    fn find(&self, query: &str) -> LanguageServerFoundSymbols {
        self.editor.find_symbols(query).unwrap()
    }

    fn times_rust_was_asked(&self) -> usize {
        self.editor.rust.received(REPO_SYMBOLS).len()
    }
}

fn names(found: &LanguageServerFoundSymbols) -> Vec<&str> {
    let names = found.symbols.iter().map(|symbol| symbol.name.as_str());
    names.collect()
}

fn states(found: &LanguageServerFoundSymbols) -> Vec<(ServerState, bool)> {
    let servers = found.servers.iter();
    servers
        .map(|searched| (searched.server.state, searched.no_answer))
        .collect()
}

#[test]
fn every_running_server_finds_names_in_open_and_closed_files() {
    let setup = setup();
    setup.run("src/retry.rs");
    setup.run("web/net.ts");
    let found = setup.find("retry");
    assert_eq!(
        names(&found),
        ["Retry", "retry", "retry_after", "with_retry"]
    );
    let closed = &found.symbols[3];
    assert_eq!(closed.path, setup.path("src/time.rs"));
    assert_eq!(closed.kind, SymbolKind::Function);
    let column = TIME.find("with_retry").unwrap() as u32;
    assert_eq!(closed.at, place(0, column));
    assert_eq!(states(&found), [(ServerState::Running, false); 2]);
    let options = &setup.editor.rust.received("initialize")[0]["params"]["initializationOptions"];
    assert_eq!(
        options["workspace"]["symbol"]["search"]["kind"],
        "all_symbols"
    );
}

#[test]
fn an_empty_query_only_says_which_servers_there_are() {
    let setup = setup();
    setup.run("src/retry.rs");
    let found = setup.find(" ");
    assert_eq!(names(&found), Vec::<&str>::new());
    assert_eq!(states(&found), [(ServerState::Running, false)]);
    assert_eq!(setup.times_rust_was_asked(), 0);
}

#[test]
fn it_never_starts_a_server() {
    let setup = setup_with(|config| config.language_servers.unused = SOON);
    assert_eq!(setup.find("retry"), LanguageServerFoundSymbols::default());
    setup.editor.open_text(&setup.path("src/retry.rs"));
    assert_eq!(states(&setup.find("retry")), [(ServerState::Ask, false)]);
    assert_eq!(setup.editor.rust.starts().len(), 0);

    setup.run("src/retry.rs");
    setup.editor.next_state(ServerState::Stopped);
    assert_eq!(
        states(&setup.find("retry")),
        [(ServerState::Stopped, false)]
    );
    thread::sleep(SOON);
    assert_eq!(setup.editor.rust.starts().len(), 1);
}

#[test]
fn it_doesnt_wait_for_a_server_that_still_reads_its_repo() {
    let setup = setup();
    setup.run("web/net.ts");
    let slow = Behavior {
        reads_the_repo_for_ms: 700,
        ..Behavior::default()
    };
    setup.editor.rust.behave(&slow).unwrap();
    let rust = setup.path("src/retry.rs");
    setup.editor.open_text(&rust);
    setup.editor.choose(&rust, RunIn::YourFolder, RunIn::Off);
    let found = setup.find("retry");
    assert_eq!(names(&found), ["retry"]);
    let expected = [
        (ServerState::Starting, false),
        (ServerState::Running, false),
    ];
    assert_eq!(states(&found), expected);
    setup.editor.next_state(ServerState::Running);
    assert_eq!(setup.find("retry").symbols.len(), 4);
}

#[test]
fn a_newer_search_ends_the_older_one() {
    let setup = setup();
    setup.run("src/retry.rs");
    thread::scope(|scope| {
        let older = scope.spawn(|| setup.editor.find_symbols(NEVER_ANSWERS));
        wait_until("the server got the older search", || {
            setup.times_rust_was_asked() == 1
        });
        assert_eq!(setup.find("sleep").symbols.len(), 1);
        let error = rpc_error(older.join().unwrap());
        assert_eq!(error.code, code::INTERNAL_ERROR);
        assert!(error.message.contains("newer search"), "{}", error.message);
    });
}

#[test]
fn a_server_with_no_answer_doesnt_take_the_others_with_it() {
    let setup = setup_with(|config| config.language_servers.answer = SOON);
    let silent = Behavior {
        ignores_symbol_searches: true,
        ..Behavior::default()
    };
    setup.editor.typescript.behave(&silent).unwrap();
    setup.run("src/retry.rs");
    setup.run("web/net.ts");
    let found = setup.find("retry");
    assert_eq!(names(&found), ["Retry", "retry_after", "with_retry"]);
    let expected = [(ServerState::Running, false), (ServerState::Running, true)];
    assert_eq!(states(&found), expected);
}

#[test]
fn an_arms_worktree_answers_only_when_your_folder_has_no_server() {
    let setup = setup();
    let worktree = setup.editor.worktree_of_a_new_arm();
    let in_the_worktree = worktree.join("src/retry.rs");
    write(&worktree, "src/retry.rs", "fn retry_in_the_worktree() {}\n");
    setup
        .editor
        .choose(&in_the_worktree, RunIn::Everywhere, RunIn::Off);
    setup.editor.open_running(&in_the_worktree);
    let found = setup.find("retry");
    assert_eq!(found.servers[0].server.worktree, worktree);
    assert_eq!(found.servers[0].folder, setup.repo.path());
    assert_eq!(names(&found), ["retry_in_the_worktree"]);
    assert_eq!(found.symbols[0].path, in_the_worktree);

    setup.run("src/retry.rs");
    let found = setup.find("retry");
    assert_eq!(names(&found), ["Retry", "retry_after", "with_retry"]);
    assert_eq!(found.servers.len(), 1);
    assert_eq!(found.servers[0].server.worktree, setup.repo.path());
}

#[test]
fn a_session_that_isnt_there_is_an_error() {
    let setup = setup();
    let params = LanguageServerFindSymbolsParams {
        session: SessionId("gone".to_string()),
        query: "retry".to_string(),
    };
    let error = rpc_error(setup.editor.app().find_symbols(&params));
    assert_eq!(error.code, code::NOT_FOUND);
}
