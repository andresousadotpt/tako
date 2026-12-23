use std::path::{Path, PathBuf};
use std::thread;

use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, wait_until, write};
use tako_protocol::code;
use tako_protocol::language_server::{RunIn, SymbolKind, TextPlace, TextSpan};
use tako_testkit::fake_language_server::NEVER_ANSWERS;

const RETRY: &str = "trait Backoff {\n    fn delay();\n}\n/* 🐙 */ fn run() { delay() }\n";
const SAME_SYMBOL: &str = "textDocument/documentHighlight";
const SYMBOLS: &str = "textDocument/documentSymbol";

struct Setup {
    editor: Editor,
    repo: tempfile::TempDir,
}

fn setup() -> Setup {
    let repo = repo_with_readme("# web\n");
    let fakes = Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    };
    Setup {
        editor: Editor::open(&fakes, repo.path()),
        repo,
    }
}

impl Setup {
    fn write(&self, path: &str, text: &str) -> PathBuf {
        write(self.repo.path(), path, text);
        self.repo.path().join(path)
    }

    fn open(&self, path: &str, text: &str) -> PathBuf {
        let file = self.write(path, text);
        self.editor.choose(&file, RunIn::YourFolder, RunIn::Off);
        self.editor.open_running(&file);
        file
    }
}

fn span(start: TextPlace, end: TextPlace) -> TextSpan {
    TextSpan { start, end }
}

#[test]
fn the_names_in_a_file_are_a_tree() {
    let setup = setup();
    let file = setup.open("src/retry.rs", RETRY);
    let symbols = setup.editor.symbols(&file, 1).unwrap();
    let [backoff, run] = symbols.as_slice() else {
        panic!("{symbols:?}");
    };
    assert_eq!(
        (backoff.name.as_str(), backoff.kind),
        ("Backoff", SymbolKind::Trait)
    );
    assert_eq!(backoff.children[0].name, "delay");
    assert_eq!(backoff.children[0].at, place(1, 7));
    assert_eq!((run.name.as_str(), run.kind), ("run", SymbolKind::Function));
    let asked = setup.editor.rust.received("initialize");
    let text = &asked[0]["params"]["capabilities"]["textDocument"];
    assert_eq!(
        text["documentSymbol"]["hierarchicalDocumentSymbolSupport"],
        true
    );
}

#[test]
fn the_same_symbol_counts_in_bytes() {
    let setup = setup();
    let file = setup.open("src/retry.rs", RETRY);
    let column = RETRY.lines().nth(3).unwrap().find("delay").unwrap() as u32;
    let spans = setup.editor.same_symbol(&file, 1, place(1, 9)).unwrap();
    let expected = [
        span(place(1, 7), place(1, 12)),
        span(place(3, column), place(3, column + 5)),
    ];
    assert_eq!(spans, expected);
}

#[test]
fn an_answer_for_an_older_version_never_comes() {
    let setup = setup();
    let file = setup.open("src/retry.rs", RETRY);
    setup.editor.edit(&file, 2, (0, 0, "\n")).unwrap();
    let at = place(1, 9);
    let same_symbol = setup.editor.same_symbol(&file, 1, at).map(drop);
    let symbols = setup.editor.symbols(&file, 1).map(drop);
    for old in [same_symbol, symbols] {
        assert_eq!(rpc_error(old).code, code::INVALID_PARAMS);
    }
    assert_eq!(setup.editor.symbols(&file, 2).unwrap()[0].at, place(1, 6));
}

#[test]
fn a_newer_caret_ends_the_older_request() {
    let setup = setup();
    let text = format!("fn sleep() {{}}\n{NEVER_ANSWERS}\n");
    let file = setup.open("src/time.rs", &text);
    thread::scope(|scope| {
        let older = scope.spawn(|| setup.editor.same_symbol(&file, 1, place(1, 3)));
        wait_until("the server got the older request", || {
            setup.editor.rust.received(SAME_SYMBOL).len() == 1
        });
        let newer = setup.editor.same_symbol(&file, 1, place(0, 4)).unwrap();
        assert_eq!(newer.len(), 1);
        let error = rpc_error(older.join().unwrap());
        assert_eq!(error.code, code::LANGUAGE_SERVER_NOT_READY);
    });
}

#[test]
fn a_question_never_starts_a_server_you_didnt_allow() {
    let setup = setup();
    let file = setup.write("src/retry.rs", RETRY);
    setup.editor.open_text(&file);
    let symbols = setup.editor.symbols(&file, 1).map(drop);
    let same_symbol = setup.editor.same_symbol(&file, 1, place(1, 9)).map(drop);
    for refused in [symbols, same_symbol] {
        assert_eq!(rpc_error(refused).code, code::LANGUAGE_SERVER_NOT_READY);
    }
    assert_eq!(setup.editor.rust.starts(), Vec::<serde_json::Value>::new());
    assert_eq!(setup.editor.rust.received(SYMBOLS).len(), 0);
}
