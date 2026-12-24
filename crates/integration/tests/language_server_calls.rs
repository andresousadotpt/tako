use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, write};
use tako_protocol::code;
use tako_protocol::language_server::{
    CallDirection, CallsOf, FunctionCall, LanguageServerCalls, RunIn, TextPlace,
};
use tako_testkit::fake_language_server::{
    FROM_THE_LIBRARY, FakeLanguageServer, NEVER_ANSWERS, OUTSIDE_THE_REPO,
};
use takod::Config;

const SOON: Duration = Duration::from_secs(1);
const PREPARE: &str = "textDocument/prepareCallHierarchy";
const CALLERS: &str = "callHierarchy/incomingCalls";
const QUEUE: &str =
    "/* 🐙 */ function flush() {\n  push()\n  library_name()\n}\nfunction push() {}\n";
const START: &str = "flush()\nfunction startSync() {\n  flush()\n}\n";
const MAIN: &str = "function main() {\n  startSync()\n}\n";
const ON_FLUSH: TextPlace = TextPlace {
    line: 0,
    column: 22,
};

struct Setup {
    editor: Editor,
    repo: tempfile::TempDir,
}

fn setup(files: &[(&str, &str)]) -> Setup {
    setup_with(files, |_| {})
}

fn setup_with(files: &[(&str, &str)], change: impl FnOnce(&mut Config)) -> Setup {
    let repo = repo_with_readme("# api\n");
    for (path, text) in files {
        write(repo.path(), path, text);
    }
    let fakes = Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    };
    Setup {
        editor: Editor::open_with(&fakes, repo.path(), change),
        repo,
    }
}

fn in_three_files() -> (Setup, PathBuf) {
    let setup = setup(&[
        ("src/main.ts", MAIN),
        ("src/queue.ts", QUEUE),
        ("src/start.ts", START),
    ]);
    let file = setup.open("src/queue.ts");
    (setup, file)
}

impl Setup {
    fn open(&self, path: &str) -> PathBuf {
        let file = self.repo.path().join(path);
        self.editor.choose(&file, RunIn::YourFolder, RunIn::Off);
        self.editor.open_running(&file);
        file
    }

    fn server(&self) -> &FakeLanguageServer {
        &self.editor.typescript
    }

    fn callers(&self, file: &Path, of: CallsOf) -> LanguageServerCalls {
        let found = self.editor.calls(file, 1, of, CallDirection::Callers);
        found.unwrap()
    }

    fn shown(&self, found: &LanguageServerCalls) -> Vec<(String, String, TextPlace)> {
        let shown = |call: &FunctionCall| {
            let path = call.path.strip_prefix(self.repo.path());
            let path = path.unwrap_or(&call.path).display().to_string();
            (call.name.clone(), path, call.at.start)
        };
        found.calls.iter().map(shown).collect()
    }
}

fn call(name: &str, path: &str, at: TextPlace) -> (String, String, TextPlace) {
    (name.to_string(), path.to_string(), at)
}

#[test]
fn a_function_has_callers_and_each_level_is_asked_on_its_own() {
    let (setup, file) = in_three_files();
    let found = setup.callers(&file, CallsOf::At(ON_FLUSH));
    assert!(found.function.is_some());
    let expected = [
        call("startSync", "src/start.ts", place(1, 9)),
        call("start.ts", "src/start.ts", place(0, 0)),
    ];
    assert_eq!(setup.shown(&found), expected);
    assert_eq!(setup.server().received(CALLERS).len(), 1);

    let deeper = setup.callers(&file, CallsOf::Call(found.calls[0].id));
    let expected = [call("main", "src/main.ts", place(0, 9))];
    assert_eq!(setup.shown(&deeper), expected);
    assert_eq!(setup.server().received(PREPARE).len(), 1);
    let last = setup.callers(&file, CallsOf::Call(deeper.calls[0].id));
    assert_eq!((last.function.is_some(), last.total), (true, 0));
}

#[test]
fn callees_leave_out_a_function_that_is_in_no_file() {
    let (setup, file) = in_three_files();
    let callers = setup.callers(&file, CallsOf::At(ON_FLUSH));
    let of = CallsOf::Call(callers.function.unwrap());
    let found = setup.editor.calls(&file, 1, of, CallDirection::Callees);
    let found = found.unwrap();
    let expected = [
        call("push", "src/queue.ts", place(4, 9)),
        call(FROM_THE_LIBRARY, OUTSIDE_THE_REPO, place(0, 0)),
    ];
    assert_eq!(setup.shown(&found), expected);
}

#[test]
fn a_word_that_is_no_function_says_so() {
    let (setup, file) = in_three_files();
    let found = setup.callers(&file, CallsOf::At(place(0, 13)));
    assert_eq!((found.function, found.total), (None, 0));
    assert!(setup.server().received(CALLERS).is_empty());
}

#[test]
fn a_function_with_many_places_asks_about_the_first_ten() {
    let queue = "function flush() {}\n".repeat(12);
    let setup = setup(&[("src/queue.ts", &queue), ("src/start.ts", START)]);
    let file = setup.open("src/queue.ts");
    let found = setup.callers(&file, CallsOf::At(place(0, 9)));
    assert_eq!(found.calls[0].name, "startSync");
    assert_eq!(setup.server().received(CALLERS).len(), 10);
}

#[test]
fn a_call_that_moved_or_was_never_sent_is_not_found() {
    let (setup, file) = in_three_files();
    let found = setup.callers(&file, CallsOf::At(ON_FLUSH));
    let start = setup.repo.path().join("src/start.ts");
    fs::write(&start, format!("\n{START}")).unwrap();
    let ask = |id| {
        let of = CallsOf::Call(id);
        let answer = setup.editor.calls(&file, 1, of, CallDirection::Callers);
        rpc_error(answer).code
    };
    assert_eq!(ask(found.calls[0].id), code::NOT_FOUND);
    let mut unknown = found.calls[0].id;
    unknown.0 += 1_000_000;
    assert_eq!(ask(unknown), code::NOT_FOUND);
    assert_eq!(setup.server().received(CALLERS).len(), 1);
}

#[test]
fn an_old_version_has_no_answer_and_a_silent_server_isnt_ready() {
    let text = format!("function {NEVER_ANSWERS}() {{}}\n");
    let files = [("src/queue.ts", text.as_str())];
    let setup = setup_with(&files, |config| config.language_servers.answer = SOON);
    let file = setup.open("src/queue.ts");
    let ask = |version| {
        let of = CallsOf::At(place(0, 12));
        let answer = setup
            .editor
            .calls(&file, version, of, CallDirection::Callers);
        rpc_error(answer).code
    };
    assert_eq!(ask(0), code::INVALID_PARAMS);
    assert_eq!(ask(1), code::LANGUAGE_SERVER_NOT_READY);
}
