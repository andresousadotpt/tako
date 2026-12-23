use std::path::{Path, PathBuf};
use std::thread;

use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, wait_until, write};
use tako_protocol::code;
use tako_protocol::language_server::{
    CompletionAsked, CompletionRow, LineSpan, MAX_COMPLETION_ROWS, RunIn, TextSpan,
};
use tako_testkit::fake_language_server::NEVER_ANSWERS;

const COMPLETION: &str = "textDocument/completion";
const SIGNATURE: &str = "textDocument/signatureHelp";
const RESOLVE: &str = "completionItem/resolve";
const TYPING: CompletionAsked = CompletionAsked::Typing;
const RETRY: &str = "function withRetry(ms: number): void {}\nconst width = 1\n/* é */ w\n";
const LINE: u32 = 2;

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

    fn type_text(&self, file: &Path, version: i32, start: usize, text: &str) {
        let edit = (start, start, text);
        self.editor.edit(file, version, edit).unwrap();
    }
}

fn labels(rows: &[CompletionRow]) -> Vec<&str> {
    rows.iter().map(|row| row.label.as_str()).collect()
}

#[test]
fn the_server_is_asked_once_per_word() {
    let setup = setup();
    let file = setup.open("src/retry.ts", RETRY);
    let end = RETRY.len() - 1;
    let line = RETRY.lines().nth(2).unwrap().len() as u32;
    let complete = |version, column, asked| {
        let at = place(LINE, column);
        setup.editor.complete(&file, version, at, asked).unwrap()
    };
    assert_eq!(labels(&complete(1, line, TYPING)), ["withRetry", "width"]);
    setup.type_text(&file, 2, end, "i");
    setup.type_text(&file, 3, end + 1, "t");
    let rows = complete(3, line + 2, TYPING);
    assert_eq!(labels(&rows), ["withRetry", "width"]);
    assert_eq!(rows[0].text, "withRetry");
    let word = TextSpan {
        start: place(LINE, line - 1),
        end: place(LINE, line + 2),
    };
    assert_eq!(rows[0].span, word);
    let asked = setup.editor.typescript.received(COMPLETION);
    assert_eq!(asked.len(), 1);
    complete(3, line + 2, CompletionAsked::Key);
    assert_eq!(setup.editor.typescript.received(COMPLETION).len(), 2);
    let started = setup.editor.typescript.received("initialize");
    let text = &started[0]["params"]["capabilities"]["textDocument"];
    assert_eq!(
        text["completion"]["completionItem"]["snippetSupport"],
        false
    );
}

#[test]
fn an_answer_that_isnt_complete_is_asked_again_on_each_key() {
    let setup = setup();
    let text = "fn init() {}\nin\n";
    let file = setup.open("src/a.rs", text);
    let complete = |version, column| {
        let at = place(1, column);
        setup.editor.complete(&file, version, at, TYPING).unwrap()
    };
    assert_eq!(labels(&complete(1, 2)), ["init"]);
    setup.type_text(&file, 2, text.len() - 1, "i");
    assert_eq!(labels(&complete(2, 3)), ["init"]);
    assert_eq!(setup.editor.rust.received(COMPLETION).len(), 2);
}

#[test]
fn a_huge_answer_is_cut() {
    let setup = setup();
    let names: String = (0..5_000)
        .map(|number| format!("fn name{number}() {{}}\n"))
        .collect();
    let file = setup.open("src/a.rs", &format!("{names}na\n"));
    let at = place(5_000, 2);
    let rows = setup.editor.complete(&file, 1, at, TYPING).unwrap();
    assert_eq!(rows.len(), MAX_COMPLETION_ROWS);
    assert_eq!(rows[0].label, "name0");
}

#[test]
fn docs_come_after_the_list_and_once_per_row() {
    let setup = setup();
    let file = setup.open("src/retry.ts", RETRY);
    let docs = |version| setup.editor.completion_docs(&file, version).unwrap();
    assert!(docs(1).is_empty());
    let at = place(LINE, 10);
    setup.editor.complete(&file, 1, at, TYPING).unwrap();
    let found = docs(1);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].detail.as_deref(), Some("(ms: number): void"));
    assert_eq!(found[0].docs.as_deref(), Some("Docs of withRetry."));
    assert_eq!(docs(1), found);
    assert_eq!(setup.editor.typescript.received(RESOLVE).len(), 2);
}

#[test]
fn an_answer_for_an_older_version_never_comes() {
    let setup = setup();
    let file = setup.open("src/retry.ts", RETRY);
    setup.type_text(&file, 2, 0, "\n");
    let at = place(LINE, 10);
    let rows = setup.editor.complete(&file, 1, at, TYPING).map(drop);
    let docs = setup.editor.completion_docs(&file, 1).map(drop);
    let signature = setup.editor.signature(&file, 1, at).map(drop);
    for old in [rows, docs, signature] {
        assert_eq!(rpc_error(old).code, code::INVALID_PARAMS);
    }
}

#[test]
fn the_next_word_ends_the_older_request() {
    let setup = setup();
    let text = format!("fn sleep() {{}}\n{NEVER_ANSWERS}\nsl\n");
    let file = setup.open("src/time.rs", &text);
    thread::scope(|scope| {
        let older = scope.spawn(|| setup.editor.complete(&file, 1, place(1, 5), TYPING));
        wait_until("the server got the older request", || {
            setup.editor.rust.received(COMPLETION).len() == 1
        });
        let newer = setup
            .editor
            .complete(&file, 1, place(2, 2), CompletionAsked::Key)
            .unwrap();
        assert_eq!(labels(&newer), ["sleep"]);
        let error = rpc_error(older.join().unwrap());
        assert_eq!(error.code, code::LANGUAGE_SERVER_NOT_READY);
    });
}

#[test]
fn a_signature_lights_the_parameter_you_type() {
    let setup = setup();
    let text = "fn retry(tries: u32, wait: u64) {}\nretry(3, \nfn now() {}\nnow(\n";
    let file = setup.open("src/a.rs", text);
    let signature = |line, column| {
        let at = place(line, column);
        setup.editor.signature(&file, 1, at).unwrap()
    };
    let first = signature(1, 6).unwrap();
    assert_eq!(first.label, "fn retry(tries: u32, wait: u64)");
    let spans = [
        LineSpan { start: 9, end: 19 },
        LineSpan { start: 21, end: 30 },
    ];
    assert_eq!(first.parameters, spans);
    assert_eq!(first.active, Some(0));
    assert_eq!(first.docs.as_deref(), Some("Docs of retry."));
    assert_eq!(signature(1, 9).unwrap().active, Some(1));
    let without_parameters = signature(3, 4).unwrap();
    assert!(without_parameters.parameters.is_empty());
    assert_eq!(without_parameters.active, None);
    assert_eq!(signature(0, 0), None);
}

#[test]
fn a_question_never_starts_a_server_you_didnt_allow() {
    let setup = setup();
    let file = setup.write("src/retry.ts", RETRY);
    setup.editor.open_text(&file);
    let at = place(LINE, 10);
    let rows = setup.editor.complete(&file, 1, at, TYPING).map(drop);
    let signature = setup.editor.signature(&file, 1, at).map(drop);
    for refused in [rows, signature] {
        assert_eq!(rpc_error(refused).code, code::LANGUAGE_SERVER_NOT_READY);
    }
    for asked in [COMPLETION, SIGNATURE] {
        assert_eq!(setup.editor.typescript.received(asked).len(), 0);
    }
}
