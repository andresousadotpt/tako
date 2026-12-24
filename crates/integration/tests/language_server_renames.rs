use std::fs;
use std::path::{Path, PathBuf};

use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, write};
use tako_protocol::language_server::{
    CantEditReason, CantMakeEdit, EditAction, EditBase, EditSet, Fix, FixKind, RunIn, TextPlace,
    TextSpan,
};
use tako_protocol::{RpcError, code};
use tako_testkit::fake_language_server::{
    CHANGES_A_FILE_EVERY_TIME, CHANGES_A_FILE_ONCE, EXTRACT, FIX_IN_ANOTHER_FILE, FROM_THE_LIBRARY,
    FakeLanguageServer, IN_FILES_OUTSIDE, MOVE_TO_A_FILE, READ_FROM_AN_OLD_TEXT,
};
use takod::trust::digest::bytes_hash;

const RENAME: &str = "textDocument/rename";
const DEFINITION: &str = "function sleep(ms) {}\n";
const USE: &str = "import { sleep } from \"./time\"\n/* 🐙 */ sleep(1)\n";
const ON_THE_USE: TextPlace = TextPlace {
    line: 1,
    column: 12,
};
const ON_THE_DEFINITION: TextPlace = TextPlace {
    line: 0,
    column: 10,
};

struct Setup {
    editor: Editor,
    repo: tempfile::TempDir,
}

fn setup(files: &[(&str, &str)]) -> Setup {
    let repo = repo_with_readme("# api\n");
    for (path, text) in files {
        write(repo.path(), path, text);
    }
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
    fn open(&self, path: &str) -> PathBuf {
        let file = self.repo.path().join(path);
        self.editor.choose(&file, RunIn::YourFolder, RunIn::Off);
        self.editor.open_running(&file);
        file
    }

    fn server(&self) -> &FakeLanguageServer {
        &self.editor.typescript
    }

    fn rename(&self, file: &Path, at: TextPlace, name: &str) -> Result<EditSet, RpcError> {
        let name = name.to_string();
        let action = EditAction::Rename { at, name };
        let made = self.editor.make_edits(file, 1, action);
        made.map_err(|error| rpc_error(Err::<EditSet, _>(error)))
    }

    fn refused(&self, file: &Path, at: TextPlace, name: &str) -> (String, CantMakeEdit) {
        let error = self.rename(file, at, name).unwrap_err();
        assert_eq!(error.code, code::CANT_MAKE_EDIT);
        let data = error.data_as().unwrap();
        (error.message, data)
    }

    fn changed(&self, set: &EditSet) -> Vec<(String, EditBase, Vec<String>)> {
        let files = set.files.iter().map(|file| {
            let path = file.path.strip_prefix(self.repo.path()).unwrap();
            let texts = file.edits.iter().map(|edit| edit.text.clone());
            (
                path.display().to_string(),
                file.base.clone(),
                texts.collect(),
            )
        });
        let mut files: Vec<_> = files.collect();
        files.sort_by_key(|(path, ..)| path.clone());
        files
    }

    fn fix(&self, file: &Path, span: TextSpan, title: &str) -> Fix {
        let fixes = self.editor.fixes(file, 1, span).unwrap();
        let is_it = |fix: &Fix| fix.title == title;
        fixes.into_iter().find(is_it).unwrap()
    }
}

fn hash_of(text: &str) -> EditBase {
    EditBase::Hash(bytes_hash(text.as_bytes()))
}

fn caret(at: TextPlace) -> TextSpan {
    TextSpan { start: at, end: at }
}

#[test]
fn a_rename_changes_every_file_from_a_use_and_from_the_definition() {
    let files = [
        ("src/net.ts", USE),
        ("src/poll.ts", USE),
        ("src/time.ts", DEFINITION),
    ];
    for (path, at) in [
        ("src/net.ts", ON_THE_USE),
        ("src/time.ts", ON_THE_DEFINITION),
    ] {
        let setup = setup(&files);
        let file = setup.open(path);
        let set = setup.rename(&file, at, "pause").unwrap();
        let expected = files.map(|(name, text)| {
            let base = if name == path {
                EditBase::Version(1)
            } else {
                hash_of(text)
            };
            let uses = vec!["pause".to_string(); text.matches("sleep").count()];
            (name.to_string(), base, uses)
        });
        assert_eq!(setup.changed(&set), expected);
        for (name, text) in files {
            let on_disk = fs::read_to_string(setup.repo.path().join(name)).unwrap();
            assert_eq!(on_disk, text);
        }
    }
}

#[test]
fn a_name_has_a_place_or_a_reason_why_it_cant_change() {
    let text = format!("sleep()\n{FROM_THE_LIBRARY}()\n");
    let setup = setup(&[("src/net.ts", &text)]);
    let file = setup.open("src/net.ts");
    let name = setup.editor.can_rename(&file, 1, place(0, 5)).unwrap();
    assert_eq!((name.start, name.end), (place(0, 0), place(0, 5)));
    let reason = |at| {
        let error = rpc_error(setup.editor.can_rename(&file, 1, at));
        assert_eq!(error.code, code::CANT_MAKE_EDIT);
        error.message
    };
    assert_eq!(
        reason(place(1, 2)),
        format!("{FROM_THE_LIBRARY} is part of TypeScript.")
    );
    assert_eq!(reason(place(0, 6)), "No references found at position");
}

#[test]
fn a_new_name_must_be_a_name() {
    let setup = setup(&[("src/time.ts", DEFINITION)]);
    let file = setup.open("src/time.ts");
    let (message, data) = setup.refused(&file, ON_THE_DEFINITION, "2pause");
    let expected = "“2pause” isn't a name. A name can't start with a number.";
    assert_eq!(message, expected);
    assert_eq!(data.reason, CantEditReason::Refused);
    assert!(setup.server().received(RENAME).is_empty());
    let same = setup.rename(&file, ON_THE_DEFINITION, "sleep").unwrap();
    assert_eq!(same, EditSet::default());
}

#[test]
fn a_rename_outside_the_worktree_is_refused_whole() {
    let text = format!("fn {IN_FILES_OUTSIDE}() {{}}\n");
    let setup = setup(&[("src/lib.rs", &text)]);
    let file = setup.open("src/lib.rs");
    let (message, data) = setup.refused(&file, place(0, 5), "pause");
    let expected = "This rename also changes 2 files outside this worktree. tako can't do that.";
    assert_eq!(message, expected);
    assert_eq!(data.reason, CantEditReason::OutsideWorktree);
}

#[test]
fn a_rename_in_a_file_that_git_ignores_is_refused_whole() {
    let files = [
        (".gitignore", "built.ts\n"),
        ("src/built.ts", USE),
        ("src/time.ts", DEFINITION),
    ];
    let setup = setup(&files);
    let file = setup.open("src/time.ts");
    let (message, data) = setup.refused(&file, ON_THE_DEFINITION, "pause");
    let expected = "This rename also changes a file that git ignores. tako can't do that.";
    assert_eq!(message, expected);
    assert_eq!(data.path.file_name().unwrap(), "built.ts");
}

#[test]
fn a_file_that_changes_while_the_server_works_starts_the_rename_again_once() {
    for (name, works) in [
        (CHANGES_A_FILE_ONCE, true),
        (CHANGES_A_FILE_EVERY_TIME, false),
    ] {
        let definition = format!("function {name}() {{}}\n");
        let uses = format!("{name}()\n");
        let setup = setup(&[("src/a.ts", &definition), ("src/b.ts", &uses)]);
        let file = setup.open("src/a.ts");
        if works {
            let set = setup.rename(&file, ON_THE_DEFINITION, "pause").unwrap();
            let on_disk = hash_of(&format!("{uses}\n"));
            assert_eq!(setup.changed(&set)[1].1, on_disk);
        } else {
            let (_, data) = setup.refused(&file, ON_THE_DEFINITION, "pause");
            assert_eq!(data.reason, CantEditReason::Changed);
            assert_eq!(data.path, setup.repo.path().join("src/b.ts"));
        }
        assert_eq!(setup.server().received(RENAME).len(), 2);
    }
}

#[test]
fn a_server_that_read_an_old_text_renames_nothing() {
    let definition = format!("function {READ_FROM_AN_OLD_TEXT}() {{}}\n");
    let setup = setup(&[("src/a.ts", &definition)]);
    let file = setup.open("src/a.ts");
    let (_, data) = setup.refused(&file, ON_THE_DEFINITION, "pause");
    assert_eq!(data.reason, CantEditReason::Changed);
}

#[test]
fn a_module_takes_its_file_along() {
    let files = [
        ("src/main.rs", "mod retry;\nretry::run()\n"),
        ("src/retry.rs", "pub fn run() {}\n"),
    ];
    let setup = setup(&files);
    let file = setup.open("src/main.rs");
    let set = setup.rename(&file, place(0, 6), "backoff").unwrap();
    let changed = setup.changed(&set);
    assert_eq!(changed[0].0, "src/backoff.rs");
    assert_eq!(changed[0].1, hash_of("pub fn run() {}\n"));
    let moved = &set.files[1];
    let from = setup.repo.path().join("src/retry.rs");
    assert_eq!(moved.rename_from, Some(from));
    assert!(moved.edits.is_empty());
}

#[test]
fn a_fix_can_change_other_files() {
    for path in ["src/retry.rs", "src/retry.ts"] {
        let other = format!("{path}.other");
        let text = "a_problem\n";
        let setup = setup(&[(path, text), (&other, text)]);
        let file = setup.open(path);
        let fix = setup.fix(&file, caret(place(0, 2)), FIX_IN_ANOTHER_FILE);
        let action = EditAction::Fix { id: fix.id };
        let set = setup.editor.make_edits(&file, 1, action.clone()).unwrap();
        let fixed = vec!["fixed".to_string()];
        let expected = [
            (path.to_string(), EditBase::Version(1), fixed.clone()),
            (other.clone(), hash_of(text), fixed),
        ];
        assert_eq!(setup.changed(&set), expected);
        write(setup.repo.path(), &other, "a_problem \n");
        let made = setup.editor.make_edits(&file, 1, action);
        if path.ends_with(".rs") {
            assert_eq!(setup.changed(&made.unwrap())[1].1, hash_of("a_problem \n"));
        } else {
            let data: CantMakeEdit = rpc_error(made).data_as().unwrap();
            assert_eq!(data.reason, CantEditReason::Changed);
        }
    }
}

#[test]
fn rust_has_refactorings() {
    let text = "mod time {\npub fn now() {}\n}\nfn run() {\n    drop(2 * 3);\n}\n";
    let setup = setup(&[("src/main.rs", text)]);
    let file = setup.open("src/main.rs");
    let picked = TextSpan {
        start: place(4, 9),
        end: place(4, 14),
    };
    let extract = setup.fix(&file, picked, EXTRACT);
    assert_eq!(extract.kind, FixKind::Refactoring);
    let action = EditAction::Fix { id: extract.id };
    let set = setup.editor.make_edits(&file, 1, action).unwrap();
    let name = set.new_name.unwrap();
    assert_eq!((name.start, name.end), (place(4, 8), place(4, 16)));
    let extract = setup.fix(&file, caret(place(0, 5)), MOVE_TO_A_FILE);
    let action = EditAction::Fix { id: extract.id };
    let set = setup.editor.make_edits(&file, 1, action).unwrap();
    let new = &setup.changed(&set)[1];
    assert_eq!((&*new.0, &new.1), ("src/time.rs", &EditBase::Create));
    assert_eq!(new.2, ["pub fn now() {}\n"]);
    assert_eq!(set.new_name, None);
}

#[test]
fn typescript_is_never_asked_for_refactorings() {
    let setup = setup(&[("src/time.ts", DEFINITION)]);
    let file = setup.open("src/time.ts");
    let picked = TextSpan {
        start: place(0, 0),
        end: place(0, 8),
    };
    assert!(setup.editor.fixes(&file, 1, picked).unwrap().is_empty());
    let asked = setup.server().received("textDocument/codeAction");
    assert_eq!(asked[0]["params"]["context"]["only"][0], "quickfix");
    assert_eq!(
        asked[0]["params"]["context"]["only"][1],
        serde_json::Value::Null
    );
}
