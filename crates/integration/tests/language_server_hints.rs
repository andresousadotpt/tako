use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, wait_until, write};
use tako_protocol::code;
use tako_protocol::language_server::{Hint, HintKind, Language, LineRange, MAX_ASKED_LINES, RunIn};
use tako_testkit::fake_language_server::{
    CHANGES_THE_HINTS, FakeLanguageServer, HINT_WITH_A_LINE_BREAK, NEVER_ANSWERS, REFUSES_HINTS,
};

const HINTS: &str = "textDocument/inlayHint";
const SOON: Duration = Duration::from_millis(500);
const RETRY: &str = "function main() {\n  /* 🐙 */ let wait = retry(3)\n  let long_type = 1\n}\n";
const FIRST_THREE: LineRange = LineRange { first: 0, last: 2 };

struct Setup {
    editor: Editor,
    file: PathBuf,
    _repo: tempfile::TempDir,
}

fn setup(path: &str, text: &str) -> Setup {
    let repo = repo_with_readme("# api\n");
    write(repo.path(), path, text);
    let fakes = Fakes {
        server: Path::new(env!("CARGO_BIN_EXE_fake-language-server")),
        agent: Path::new(env!("CARGO_BIN_EXE_fake-agent")),
    };
    let editor = Editor::open(&fakes, repo.path());
    let file = repo.path().join(path);
    editor.choose(&file, RunIn::YourFolder, RunIn::Off);
    editor.open_running(&file);
    Setup {
        editor,
        file,
        _repo: repo,
    }
}

impl Setup {
    fn asked_lines(&self, server: &FakeLanguageServer) -> Vec<(u64, u64)> {
        let asked = server.received(HINTS).into_iter();
        let line = |place: &serde_json::Value| place["line"].as_u64().unwrap();
        asked
            .map(|asked| asked["params"]["range"].clone())
            .map(|range| (line(&range["start"]), line(&range["end"])))
            .collect()
    }
}

#[test]
fn both_servers_show_types_and_parameter_names_in_the_asked_lines() {
    assert!(RETRY.contains(HINT_WITH_A_LINE_BREAK));
    for path in ["src/retry.rs", "src/retry.ts"] {
        let setup = setup(path, RETRY);
        let hint = |line, column, text: &str, kind| Hint {
            at: place(line, column),
            text: text.to_string(),
            kind,
        };
        let found = setup.editor.hints(&setup.file, 1, FIRST_THREE).unwrap();
        let expected = [
            hint(1, 21, ": number", HintKind::Type),
            hint(1, 30, "first: ", HintKind::ParameterName),
            hint(2, 15, ": { a: number }", HintKind::Type),
        ];
        assert_eq!(found, expected, "{path}");
        let last = LineRange { first: 2, last: 3 };
        let found = setup.editor.hints(&setup.file, 1, last).unwrap();
        assert_eq!(found, expected[2..], "{path}");
        let server = match Language::of(&setup.file).unwrap() {
            Language::Rust => &setup.editor.rust,
            Language::Typescript => &setup.editor.typescript,
        };
        assert_eq!(setup.asked_lines(server), [(0, 2), (2, 3)], "{path}");
    }
}

#[test]
fn a_server_is_asked_about_a_few_lines_at_most() {
    let setup = setup("src/retry.ts", &"let a = 1\n".repeat(3_000));
    let every_line = LineRange {
        first: 1,
        last: u32::MAX,
    };
    let found = setup.editor.hints(&setup.file, 1, every_line).unwrap();
    assert_eq!(found.len(), MAX_ASKED_LINES as usize);
    let last = u64::from(MAX_ASKED_LINES);
    assert_eq!(setup.asked_lines(&setup.editor.typescript), [(1, last)]);
}

#[test]
fn a_newer_request_ends_the_older_one_and_an_old_version_has_no_answer() {
    let text = format!("let a = 1 // {NEVER_ANSWERS}\n");
    let setup = setup("src/retry.ts", &text);
    thread::scope(|scope| {
        let older = scope.spawn(|| setup.editor.hints(&setup.file, 1, FIRST_THREE));
        wait_until("the server got the older request", || {
            setup.editor.typescript.received(HINTS).len() == 1
        });
        let start = text.find(NEVER_ANSWERS).unwrap();
        let edit = (start, start + NEVER_ANSWERS.len(), "");
        setup.editor.edit(&setup.file, 2, edit).unwrap();
        let newer = setup.editor.hints(&setup.file, 2, FIRST_THREE).unwrap();
        assert_eq!(newer.len(), 1);
        let error = rpc_error(older.join().unwrap());
        assert_eq!(error.code, code::LANGUAGE_SERVER_NOT_READY);
    });
    let old = setup.editor.hints(&setup.file, 1, FIRST_THREE);
    assert_eq!(rpc_error(old).code, code::INVALID_PARAMS);
}

#[test]
fn a_server_that_refuses_isnt_a_file_with_no_hints() {
    let setup = setup("src/retry.ts", &format!("let a = 1 // {REFUSES_HINTS}\n"));
    let refused = setup.editor.hints(&setup.file, 1, FIRST_THREE);
    assert_eq!(rpc_error(refused).code, code::INTERNAL_ERROR);
}

#[test]
fn the_app_hears_of_new_hints_only_after_it_asked_for_some() {
    let setup = setup(
        "src/retry.ts",
        &format!("let a = 1 // {CHANGES_THE_HINTS}\n"),
    );
    setup.editor.edit(&setup.file, 2, (0, 0, "\n")).unwrap();
    assert!(setup.editor.hint_changes_within(SOON).is_empty());
    setup.editor.hints(&setup.file, 2, FIRST_THREE).unwrap();
    setup.editor.edit(&setup.file, 3, (0, 0, "\n")).unwrap();
    let heard = setup.editor.hint_changes_within(SOON);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].language, Language::Typescript);
    assert!(setup.file.starts_with(&heard[0].worktree));
}
