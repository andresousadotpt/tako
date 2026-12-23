use std::path::{Path, PathBuf};
use std::thread;

use serde_json::json;
use tako_integration::arms::rpc_error;
use tako_integration::git::repo_with_readme;
use tako_integration::language_servers::{Editor, Fakes, place, wait_until, write};
use tako_protocol::language_server::{
    LanguageServerPlaces, LineSpan, MAX_PLACES, PlaceKind, RunIn, TextPlace,
};
use tako_protocol::{CallError, code};
use tako_testkit::fake_language_server::{HAS_NO_DEFINITION, NEVER_ANSWERS};

const TIME: &str = "function sleep() {}\nfunction lonely() {}\n";
const NET: &str = "import { sleep } from \"./time\"\n  /* 🐙 */ sleep()\n";
const REFERENCES: &str = "textDocument/references";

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
    fn open(&self, path: &str, text: &str) -> PathBuf {
        write(self.repo.path(), path, text);
        let file = self.repo.path().join(path);
        self.editor.choose(&file, RunIn::YourFolder, RunIn::Off);
        self.editor.open_running(&file);
        file
    }

    fn uses(&self, file: &Path, at: TextPlace) -> Result<LanguageServerPlaces, CallError> {
        self.editor.places(PlaceKind::Uses, file, 1, at)
    }
}

fn places(found: &LanguageServerPlaces) -> Vec<(&Path, TextPlace)> {
    let found = found.places.iter();
    found
        .map(|place| (place.path.as_path(), place.at))
        .collect()
}

#[test]
fn uses_have_their_line_and_leave_out_the_definition_wherever_you_ask() {
    let setup = setup();
    let time = setup.open("lib/time.ts", TIME);
    let net = setup.open("lib/net.ts", NET);
    let call = "  /* 🐙 */ ".len() as u32;
    for (file, at) in [(&time, place(0, 10)), (&net, place(1, call + 2))] {
        let found = setup.uses(file, at).unwrap();
        assert_eq!(found.total, 2);
        assert_eq!(
            places(&found),
            [
                (net.as_path(), place(0, 9)),
                (net.as_path(), place(1, call))
            ]
        );
        let shown = &found.places[1];
        assert_eq!(shown.text, "/* 🐙 */ sleep()");
        let start = call - 2;
        assert_eq!(
            shown.name,
            LineSpan {
                start,
                end: start + 5
            }
        );
    }
}

#[test]
fn a_definition_nothing_uses_has_no_uses() {
    let setup = setup();
    let time = setup.open("lib/time.ts", TIME);
    let found = setup.uses(&time, place(1, 10)).unwrap();
    assert_eq!((found.total, found.places), (0, Vec::new()));
}

#[test]
fn with_no_definition_the_server_leaves_out_what_declares_the_name() {
    let setup = setup();
    let text = format!("function {HAS_NO_DEFINITION}() {{}}\n{HAS_NO_DEFINITION}()\n");
    let file = setup.open("lib/a.ts", &text);
    let found = setup.uses(&file, place(0, 10)).unwrap();
    assert_eq!(places(&found), [(file.as_path(), place(1, 0))]);
    let asked = setup.editor.typescript.received(REFERENCES);
    let context = json!({ "includeDeclaration": false });
    assert_eq!(asked[0]["params"]["context"], context);
}

#[test]
fn implementations_and_declarations_are_kinds_of_places() {
    let setup = setup();
    let text = "trait Wait {}\nconst Fixed: u8 = 1;\nimpl Wait for Fixed {}\n";
    let file = setup.open("src/wait.rs", text);
    let find = |kind| setup.editor.places(kind, &file, 1, place(2, 15)).unwrap();
    for kind in [PlaceKind::Declaration, PlaceKind::TypeDefinition] {
        assert_eq!(places(&find(kind)), [(file.as_path(), place(1, 6))]);
    }
    let implementations = setup
        .editor
        .places(PlaceKind::Implementation, &file, 1, place(0, 7))
        .unwrap();
    assert_eq!(places(&implementations), [(file.as_path(), place(2, 5))]);
}

#[test]
fn a_huge_answer_is_counted_and_cut() {
    let setup = setup();
    let line = format!("sleep(){}\n", "\u{1}".repeat(1_000));
    let uses = line.repeat(MAX_PLACES + 10);
    let time = setup.open("lib/time.ts", &format!("function sleep() {{}}\n{uses}"));
    let found = setup.uses(&time, place(0, 10)).unwrap();
    assert_eq!(found.total, MAX_PLACES + 10);
    assert_eq!(found.places.len(), MAX_PLACES);
    assert_eq!(found.places[0].at, place(1, 0));
}

#[test]
fn a_newer_request_for_uses_ends_the_older_one() {
    let setup = setup();
    let text = format!("function sleep() {{}}\nsleep()\n{NEVER_ANSWERS}\n");
    let file = setup.open("lib/time.ts", &text);
    thread::scope(|scope| {
        let older = scope.spawn(|| setup.uses(&file, place(2, 3)));
        wait_until("the server got the older request", || {
            setup.editor.typescript.received(REFERENCES).len() == 1
        });
        let newer = setup.uses(&file, place(0, 10)).unwrap();
        assert_eq!(newer.total, 1);
        let error = rpc_error(older.join().unwrap());
        assert_eq!(error.code, code::LANGUAGE_SERVER_NOT_READY);
    });
}
