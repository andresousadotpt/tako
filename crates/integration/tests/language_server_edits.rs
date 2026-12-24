use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, wait_until, write};
use tako_protocol::language_server::{
    CantEditReason, CantMakeEdit, CompletionAsked, EditAction, EditBase, EditSet, Fix, FixId,
    FixKind, Indent, LanguageServer, RunIn, ServerState, SpanEdit, TextSpan,
};
use tako_protocol::{RpcError, code};
use tako_testkit::fake_language_server::{
    COMMAND, FIX, FIX_IN_ANOTHER_FILE, FIX_OUTSIDE, FIX_WITH_A_COMMAND, FIXED, FakeLanguageServer,
    NEVER_ANSWERS,
};

const ACTIONS: &str = "textDocument/codeAction";
const FORMATTING: &str = "textDocument/formatting";
const RUN_A_COMMAND: &str = "workspace/executeCommand";
const RUST_ANALYZER_TOML: &str = "rust-analyzer.toml";
const CODE: &str = "// é\n/* 🐙 */ a_problem\nfn run() {}  \n";
const LINE: u32 = 1;
const FORMAT: EditAction = EditAction::Format {
    indent: Indent::Spaces(4),
};

struct Setup {
    editor: Editor,
    repo: tempfile::TempDir,
}

fn setup() -> Setup {
    let repo = repo_with_readme("# api\n");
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
    fn open_with(&self, path: &str, text: &str, repo_code: RunIn) -> PathBuf {
        write(self.repo.path(), path, text);
        let file = self.repo.path().join(path);
        self.editor.choose(&file, RunIn::YourFolder, repo_code);
        self.editor.open_running(&file);
        file
    }

    fn open(&self, path: &str, text: &str) -> PathBuf {
        self.open_with(path, text, RunIn::Off)
    }

    fn server(&self, file: &Path) -> &FakeLanguageServer {
        if file.extension().is_some_and(|ending| ending == "rs") {
            &self.editor.rust
        } else {
            &self.editor.typescript
        }
    }

    fn fixes(&self, file: &Path, version: i32) -> Vec<Fix> {
        let at = place(LINE, 14);
        let caret = TextSpan { start: at, end: at };
        self.editor.fixes(file, version, caret).unwrap()
    }

    fn refused(&self, file: &Path, version: i32, action: EditAction) -> (RpcError, CantMakeEdit) {
        let error = rpc_error(self.editor.make_edits(file, version, action));
        assert_eq!(error.code, code::CANT_MAKE_EDIT);
        let data = error.data_as().unwrap();
        (error, data)
    }
}

fn titles(fixes: &[Fix]) -> Vec<&str> {
    fixes.iter().map(|fix| fix.title.as_str()).collect()
}

fn only_file(set: EditSet, file: &Path, version: i32) -> Vec<SpanEdit> {
    assert_eq!(set.files.len(), 1);
    let changed = set.files.into_iter().next().unwrap();
    assert_eq!(changed.path, file);
    assert_eq!(changed.base, EditBase::Version(version));
    changed.edits
}

fn edit(start: (u32, u32), end: (u32, u32), text: &str) -> SpanEdit {
    SpanEdit {
        span: TextSpan {
            start: place(start.0, start.1),
            end: place(end.0, end.1),
        },
        text: text.to_string(),
    }
}

#[test]
fn a_quick_fix_of_each_server_is_an_edit_set() {
    let setup = setup();
    for path in ["src/retry.rs", "src/retry.ts"] {
        let file = setup.open(path, CODE);
        let fixes = setup.fixes(&file, 1);
        assert_eq!((&*fixes[0].title, fixes[0].kind), (FIX, FixKind::QuickFix));
        let action = EditAction::Fix { id: fixes[0].id };
        let set = setup.editor.make_edits(&file, 1, action).unwrap();
        let fixed = edit((LINE, 11), (LINE, 20), FIXED);
        assert_eq!(only_file(set, &file, 1), [fixed]);
    }
}

#[test]
fn a_command_from_a_server_never_runs() {
    let setup = setup();
    let typescript = setup.open("src/retry.ts", CODE);
    let only_edits = [FIX, FIX_IN_ANOTHER_FILE, FIX_OUTSIDE];
    assert_eq!(titles(&setup.fixes(&typescript, 1)), only_edits);
    let rust = setup.open("src/retry.rs", CODE);
    let fixes = setup.fixes(&rust, 1);
    assert_eq!(titles(&fixes)[..3], only_edits);
    assert_eq!(fixes[3].title, FIX_WITH_A_COMMAND);
    let action = EditAction::Fix { id: fixes[3].id };
    let (error, data) = setup.refused(&rust, 1, action);
    assert_eq!(data.reason, CantEditReason::Refused);
    assert!(!error.message.contains(COMMAND));
    for file in [&typescript, &rust] {
        let server = setup.server(file);
        assert!(server.received(RUN_A_COMMAND).is_empty());
        let refused_the_servers_own_edit = || {
            let answers = server.received("response");
            let refused = answers
                .iter()
                .filter(|answer| answer["params"]["code"] == tako_protocol::code::METHOD_NOT_FOUND);
            refused.count() == 1
        };
        wait_until("takod answers the server", refused_the_servers_own_edit);
        assert_eq!(fs::read_to_string(file).unwrap(), CODE);
    }
}

#[test]
fn a_fix_outside_the_worktree_is_refused() {
    let setup = setup();
    for path in ["src/retry.rs", "src/retry.ts"] {
        let file = setup.open(path, CODE);
        let fixes = setup.fixes(&file, 1);
        let (error, data) = setup.refused(&file, 1, EditAction::Fix { id: fixes[2].id });
        assert_eq!(error.message, "It changes a file outside this worktree.");
        assert_eq!(data.reason, CantEditReason::OutsideWorktree);
        assert_eq!(data.path, Path::new("/elsewhere/src/lib.rs"));
    }
}

#[test]
fn a_fix_for_an_old_text_is_refused() {
    let setup = setup();
    let file = setup.open("src/retry.ts", CODE);
    let old = setup.fixes(&file, 1)[0].id;
    setup.editor.edit(&file, 2, (0, 0, "\n")).unwrap();
    let (_, data) = setup.refused(&file, 2, EditAction::Fix { id: old });
    assert_eq!(
        (data.reason, data.path),
        (CantEditReason::Changed, file.clone())
    );
    let unknown = EditAction::Fix { id: FixId(0) };
    let (_, data) = setup.refused(&file, 2, unknown);
    assert_eq!(data.reason, CantEditReason::Changed);
    let old_version = rpc_error(setup.editor.make_edits(&file, 1, FORMAT));
    assert_eq!(old_version.code, code::INVALID_PARAMS);
}

#[test]
fn format_answers_with_edits_or_the_reason() {
    let setup = setup();
    for path in ["src/retry.rs", "src/retry.ts"] {
        let file = setup.open(path, CODE);
        let set = setup.editor.make_edits(&file, 1, FORMAT).unwrap();
        assert_eq!(only_file(set, &file, 1), [edit((2, 11), (2, 13), "")]);
        let asked = setup.server(&file).received(FORMATTING);
        assert_eq!(asked[0]["params"]["options"]["tabSize"], 4);
        let end = CODE.len() - 3;
        setup.editor.edit(&file, 2, (end, end + 2, "")).unwrap();
        let set = setup.editor.make_edits(&file, 2, FORMAT).unwrap();
        assert_eq!(set, EditSet::default());
    }
    let broken = setup.open("src/broken.rs", "fn run() {\n    a_syntax_error\n}\n");
    let (error, data) = setup.refused(&broken, 1, FORMAT);
    assert_eq!(error.message, "expected “;” on line 2");
    assert_eq!(data.reason, CantEditReason::Refused);
}

#[test]
fn format_starts_no_program_with_a_rust_analyzer_toml_you_didnt_accept() {
    for (repo_code, state) in [
        (RunIn::Off, ServerState::Off),
        (RunIn::YourFolder, ServerState::Changed),
    ] {
        let setup = setup();
        let file = setup.open_with("src/retry.rs", CODE, repo_code);
        setup.editor.make_edits(&file, 1, FORMAT).unwrap();
        assert_eq!(setup.editor.rust.received(FORMATTING).len(), 1);
        let program = "rustfmt.overrideCommand = [\"tools/format\"]\n";
        write(setup.repo.path(), RUST_ANALYZER_TOML, program);
        let error = rpc_error(setup.editor.make_edits(&file, 1, FORMAT));
        assert_eq!(error.code, code::LANGUAGE_SERVER_NOT_READY);
        let shown: LanguageServer = error.data_as().unwrap();
        assert_eq!(shown.state, state);
        assert_eq!(shown.file.as_deref(), Some(Path::new(RUST_ANALYZER_TOML)));
        assert_eq!(setup.editor.rust.received(FORMATTING).len(), 1);
        assert_eq!(setup.editor.rust.starts().len(), 1);
    }
}

#[test]
fn a_newer_format_ends_an_older_one_that_hangs() {
    let setup = setup();
    let hangs = format!("// {NEVER_ANSWERS}\nlet a = 1;  \n");
    let file = setup.open("src/retry.ts", &hangs);
    thread::scope(|threads| {
        let older = threads.spawn(|| setup.editor.make_edits(&file, 1, FORMAT));
        wait_until("the server is asked", || {
            !setup.editor.typescript.received(FORMATTING).is_empty()
        });
        setup
            .editor
            .edit(&file, 2, (0, hangs.len(), "a  \n"))
            .unwrap();
        let set = setup.editor.make_edits(&file, 2, FORMAT).unwrap();
        assert_eq!(only_file(set, &file, 2), [edit((0, 1), (0, 3), "")]);
        assert!(older.join().unwrap().is_err());
    });
}

#[test]
fn organize_imports_sorts_them_in_typescript() {
    let setup = setup();
    let imports = "import b from \"b\"\nimport a from \"a\"\n\na(b)\n";
    let file = setup.open("src/retry.ts", imports);
    let organize = EditAction::OrganizeImports;
    let set = setup.editor.make_edits(&file, 1, organize.clone()).unwrap();
    let sorted = "import a from \"a\"\nimport b from \"b\"\n";
    assert_eq!(only_file(set, &file, 1), [edit((0, 0), (2, 0), sorted)]);
    let asked = setup.editor.typescript.received(ACTIONS);
    assert_eq!(asked[0]["params"]["range"]["end"]["line"], 4);
    setup
        .editor
        .edit(&file, 2, (0, imports.len() - 6, sorted))
        .unwrap();
    let set = setup.editor.make_edits(&file, 2, organize).unwrap();
    assert_eq!(set, EditSet::default());
}

#[test]
fn a_huge_answer_comes_back_whole() {
    let setup = setup();
    let lines = 50_000;
    let file = setup.open("src/big.ts", &"a  \n".repeat(lines));
    let set = setup.editor.make_edits(&file, 1, FORMAT).unwrap();
    assert_eq!(only_file(set, &file, 1).len(), lines);
}

#[test]
fn a_name_you_must_import_brings_its_import() {
    let setup = setup();
    for (path, source, import) in [
        ("src/a.ts", "./time", "import { sleep } from \"./time\";\n"),
        ("src/a.rs", "use time::sleep", "use time::sleep;\n"),
    ] {
        let file = setup.open(path, "// elsewhere: sleep\n\nsl\n");
        let typing = CompletionAsked::Typing;
        let rows = setup
            .editor
            .complete(&file, 1, place(2, 2), typing)
            .unwrap();
        assert_eq!((&*rows[0].label, rows[0].needs_import), ("sleep", true));
        assert_eq!(rows[0].detail.as_deref(), Some(source));
        let docs = setup.editor.completion_docs(&file, 1).unwrap();
        assert_eq!(docs[0].import, [edit((0, 0), (0, 0), import)]);
        assert_eq!(docs[0].code, None);
    }
}
