use std::fs;
use std::iter;
use std::path::PathBuf;
use std::time::Duration;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::file::{FileWithText, LineWithText, TextFound, UnreadFolder};
use tako_protocol::language_server::TextPlace;
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;
use tempfile::TempDir;

use super::super::{Harness, session};
use super::{
    error, headings, hints, is_open, lose_takod, message, notes, press, read_palette, selected,
    titles, two_sessions, type_text,
};
use crate::editor::view::OpenInEditor;
use crate::palette::rows::{Again, Note};
use crate::workspace::Selection;

pub(super) struct Repo {
    pub(super) harness: Harness,
    _root: TempDir,
    pub(super) folder: PathBuf,
}

impl Repo {
    pub(super) fn with(files: &[(&str, &str)], cx: &mut TestAppContext) -> Repo {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap().join("api");
        fs::create_dir(&folder).unwrap();
        for (file, text) in files {
            fs::write(folder.join(file), text).unwrap();
        }
        let takod = FakeTakod::new();
        takod.set_sessions(vec![session("api", &folder.display().to_string())]);
        let info = json!({
            "session": "api", "folders": [folder], "repos": [],
            "mode": "ask", "model": null, "arms": [],
        });
        takod.set_reply(method::SESSION_GET, info);
        Repo {
            harness: Harness::start_with(cx, takod, true),
            _root: root,
            folder,
        }
    }

    fn find(&self, text: &str, cx: &mut TestAppContext) {
        press(&self.harness, "cmd-shift-f", cx);
        type_text(&self.harness, text, cx);
    }

    fn file(&self, path: &str, lines: &[(u32, u32, &str)]) -> FileWithText {
        let lines = lines.iter().map(|(line, column, text)| {
            let at = TextPlace {
                line: *line,
                column: *column,
            };
            let first_letter = text.chars().next().map_or(0, char::len_utf8);
            LineWithText::new(at, text.to_string(), iter::once(0..first_letter))
        });
        FileWithText {
            folder: self.folder.clone(),
            path: PathBuf::from(path),
            repo: None,
            matches: lines.collect(),
        }
    }

    fn tell(&self, files: Vec<FileWithText>, done: bool, cx: &mut TestAppContext) {
        let takod = &self.harness.takod;
        takod.tell_text_found(TextFound {
            search: takod.newest_text_search(),
            files,
            searching: if done {
                Vec::new()
            } else {
                vec![self.folder.clone()]
            },
            failed: Vec::new(),
            cut_short: false,
            done,
        });
        cx.run_until_parked();
    }

    fn asked(&self) -> Vec<Value> {
        self.harness.takod.sent(method::FILE_SEARCH_TEXT)
    }

    fn asked_for(&self) -> Vec<Value> {
        let asked = self.asked().into_iter();
        asked.map(|params| params["query"].clone()).collect()
    }

    pub(super) fn caret(&self, cx: &mut TestAppContext) -> Option<(PathBuf, u32, u32)> {
        self.harness
            .window(cx)
            .read_with(cx, |workspace, cx| {
                let editor = workspace.session_view().read(cx).editor().read(cx);
                let file = editor.shown_file()?;
                let caret = file.text.read(cx).cursor_position();
                Some((file.key.path.clone(), caret.line, caret.character))
            })
            .unwrap()
    }

    fn type_in_the_file(&self, file: &str, text: &str, cx: &mut TestAppContext) {
        self.harness.click("session-api", cx);
        let file = OpenInEditor {
            path: self.folder.join(file),
            at: None,
        };
        let window = self.harness.window(cx);
        window
            .update(cx, |workspace, window, cx| {
                let view = workspace.session_view().clone();
                view.update(cx, |view, cx| view.open_file(file, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
        type_text(&self.harness, text, cx);
    }
}

fn count(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    read_palette(harness, cx, |palette, _| {
        palette
            .groups()
            .first()
            .and_then(|group| group.count.clone())
    })
}

#[gpui::test]
fn enter_opens_the_file_at_the_match(cx: &mut TestAppContext) {
    let text = "one\ntwo\n  é retry\n";
    let repo = Repo::with(&[("a.ts", text), ("b.ts", text)], cx);
    repo.find("retry", cx);
    assert_eq!(
        repo.asked().last().unwrap(),
        &json!({
            "session": "api", "query": "retry", "skip": [], "case": false,
            "word": false, "pattern": false, "limit": 1000,
        })
    );
    let line = [(2, 5, "é retry")];
    repo.tell(vec![repo.file("a.ts", &line)], false, cx);
    assert_eq!(count(&repo.harness, cx).as_deref(), Some("1 so far"));
    repo.tell(vec![repo.file("b.ts", &line)], true, cx);
    assert_eq!(count(&repo.harness, cx).as_deref(), Some("2 in 2 files"));
    assert_eq!(hints(&repo.harness, cx), ["↑↓ move", "↵ open"]);
    press(&repo.harness, "down", cx);
    press(&repo.harness, "enter", cx);
    assert!(!is_open(&repo.harness, cx));
    let api = Selection::Session(SessionId("api".to_string()));
    assert_eq!(repo.harness.selection(cx), api);
    assert_eq!(repo.caret(cx), Some((repo.folder.join("b.ts"), 2, 4)));
}

#[gpui::test]
fn the_row_you_picked_stays_while_more_lines_come(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    repo.find("retry", cx);
    let lines = [(0, 0, "one retry"), (1, 0, "two retry")];
    repo.tell(vec![repo.file("a.ts", &lines)], false, cx);
    press(&repo.harness, "down", cx);
    repo.tell(vec![repo.file("b.ts", &[(4, 0, "more")])], true, cx);
    assert_eq!(selected(&repo.harness, cx).as_deref(), Some("two retry"));
    assert_eq!(
        titles(&repo.harness, cx),
        ["one retry", "two retry", "more"]
    );
}

#[gpui::test]
fn enter_waits_for_the_lines_of_what_you_typed(cx: &mut TestAppContext) {
    let repo = Repo::with(&[("old.ts", "ret\n"), ("new.ts", "retry\n")], cx);
    repo.find("ret", cx);
    repo.tell(vec![repo.file("old.ts", &[(0, 0, "ret")])], true, cx);
    type_text(&repo.harness, "ry", cx);
    assert_eq!(selected(&repo.harness, cx).as_deref(), Some("ret"));
    press(&repo.harness, "enter", cx);
    assert!(is_open(&repo.harness, cx));
    repo.tell(vec![repo.file("new.ts", &[(0, 0, "retry")])], false, cx);
    assert!(!is_open(&repo.harness, cx));
    assert_eq!(repo.caret(cx), Some((repo.folder.join("new.ts"), 0, 0)));
}

#[gpui::test]
fn the_switches_search_again(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    repo.find("retry", cx);
    for (switch, name) in [
        ("text-search-match-case", "case"),
        ("text-search-whole-word", "word"),
        ("text-search-pattern", "pattern"),
    ] {
        repo.harness.click(switch, cx);
        assert_eq!(repo.asked().last().unwrap()[name], json!(true), "{name}");
    }
    repo.harness.click("text-search-pattern", cx);
    assert_eq!(repo.asked().last().unwrap()["pattern"], json!(false));
    type_text(&repo.harness, "x", cx);
    assert_eq!(repo.asked().last().unwrap()["query"], "retryx");
}

#[gpui::test]
fn each_switch_has_a_key(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    let window = repo.harness.window(cx);
    repo.find("retry", cx);
    for (keys, name) in [
        ("alt-cmd-c", "case"),
        ("alt-cmd-w", "word"),
        ("alt-cmd-r", "pattern"),
    ] {
        for is_on in [true, false] {
            cx.simulate_keystrokes(window.into(), keys);
            cx.run_until_parked();
            let asked = repo.asked().last().unwrap().clone();
            assert_eq!(asked[name], json!(is_on), "{name}");
            assert_eq!(asked["query"], "retry", "{name}");
        }
    }
}

#[gpui::test]
fn a_wrong_pattern_says_where_and_isnt_sent(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    repo.find("withRetry", cx);
    repo.harness.click("text-search-pattern", cx);
    let before = repo.asked().len();
    type_text(&repo.harness, "(", cx);
    let wrong = "The pattern is wrong at character 10: “(” has no “)”. To find the text as it is, turn off Pattern.";
    assert_eq!(message(&repo.harness, cx), wrong);
    assert!(repo.harness.is_on_screen("text-search-wrong-pattern", cx));
    assert!(!repo.harness.is_on_screen("palette-list", cx));
    assert_eq!(hints(&repo.harness, cx), ["Esc close"]);
    press(&repo.harness, "enter", cx);
    assert!(is_open(&repo.harness, cx));
    let stops = &repo.asked_for()[before..];
    assert_eq!(stops, [json!("")]);
    repo.harness.click("text-search-pattern", cx);
    assert_eq!(repo.asked_for().last().unwrap(), "withRetry(");
}

#[gpui::test]
fn with_no_match_it_says_what_tako_skips(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    repo.find("", cx);
    assert_eq!(message(&repo.harness, cx), "Type the text to find.");
    type_text(&repo.harness, "withRety", cx);
    assert_eq!(
        notes(&repo.harness, cx),
        [Note::Detail("Searching api…".to_string())]
    );
    repo.tell(Vec::new(), true, cx);
    assert_eq!(message(&repo.harness, cx), "No text matches “withRety”");
    assert_eq!(hints(&repo.harness, cx), ["Esc close"]);
    press(&repo.harness, "escape", cx);
    assert!(!is_open(&repo.harness, cx));
}

#[gpui::test]
fn closing_the_palette_stops_the_search(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    repo.find("retry", cx);
    press(&repo.harness, "escape", cx);
    assert_eq!(repo.asked_for().last().unwrap(), "");
    repo.find("retry", cx);
    repo.tell(Vec::new(), true, cx);
    press(&repo.harness, "escape", cx);
    assert_eq!(repo.asked_for().last().unwrap(), "retry");
}

#[gpui::test]
fn your_unsaved_text_is_searched_and_takod_skips_the_file(cx: &mut TestAppContext) {
    let repo = Repo::with(&[("a.ts", "retry\n"), ("b.ts", "one\n")], cx);
    repo.type_in_the_file("b.ts", "retry it ", cx);
    repo.find("retry", cx);
    let skipped = json!([repo.folder.join("b.ts")]);
    assert_eq!(repo.asked().last().unwrap()["skip"], skipped);
    let files = vec![
        repo.file("a.ts", &[(0, 0, "retry")]),
        repo.file("b.ts", &[]),
    ];
    repo.tell(files, true, cx);
    assert_eq!(titles(&repo.harness, cx), ["retry", "retry it one"]);
    assert!(repo.harness.is_on_screen("text-search-unsaved", cx));
    assert_eq!(count(&repo.harness, cx).as_deref(), Some("2 in 2 files"));
}

#[gpui::test]
fn the_palette_shows_the_first_lines_last(cx: &mut TestAppContext) {
    let repo = Repo::with(&[("a.ts", "retry\n")], cx);
    press(&repo.harness, "cmd-k", cx);
    type_text(&repo.harness, "retry", cx);
    assert_eq!(repo.asked().last().unwrap()["limit"], json!(5));
    let takod = &repo.harness.takod;
    takod.tell_text_found(TextFound {
        search: takod.newest_text_search(),
        files: vec![repo.file("a.ts", &[(0, 0, "retry")])],
        searching: Vec::new(),
        failed: Vec::new(),
        cut_short: true,
        done: true,
    });
    cx.run_until_parked();
    assert_eq!(headings(&repo.harness, cx), ["New session", "Text"]);
    assert_eq!(notes(&repo.harness, cx), []);
    let more = read_palette(&repo.harness, cx, |palette, _| palette.groups()[1].more);
    assert_eq!(more, Some("⇧⌘F shows more"));
    let beside = "palette-beside-the-heading";
    assert!(repo.harness.is_on_screen(beside, cx));
    let new_session = selected(&repo.harness, cx).unwrap();
    assert!(new_session.starts_with("New session"), "{new_session}");
    press(&repo.harness, "cmd-shift-f", cx);
    assert_eq!(repo.asked().last().unwrap()["query"], "retry");
    assert_eq!(repo.asked().last().unwrap()["limit"], json!(1000));
    assert!(repo.harness.is_on_screen("text-search-switches", cx));
    press(&repo.harness, "cmd-shift-f", cx);
    assert!(is_open(&repo.harness, cx));
    press(&repo.harness, "cmd-k", cx);
    assert!(!is_open(&repo.harness, cx));
}

#[gpui::test]
fn the_action_opens_an_empty_text_search(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    press(&repo.harness, "cmd-k", cx);
    type_text(&repo.harness, "text search", cx);
    press(&repo.harness, "enter", cx);
    assert_eq!(message(&repo.harness, cx), "Type the text to find.");
    type_text(&repo.harness, "retry", cx);
    assert_eq!(repo.asked_for().last().unwrap(), "retry");
}

#[gpui::test]
fn a_folder_it_cant_read_offers_another_try(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    repo.find("retry", cx);
    let takod = &repo.harness.takod;
    takod.tell_text_found(TextFound {
        search: takod.newest_text_search(),
        files: vec![repo.file("a.ts", &[(0, 0, "retry")])],
        searching: Vec::new(),
        failed: vec![UnreadFolder {
            folder: PathBuf::from("/Users/example/api"),
            reason: "permission denied".to_string(),
        }],
        cut_short: false,
        done: true,
    });
    cx.run_until_parked();
    let error = "tako can't read /Users/example/api: permission denied";
    assert_eq!(
        notes(&repo.harness, cx),
        [Note::ErrorToTryAgain {
            error: error.to_string(),
            again: Again::Text,
        }]
    );
    let before = repo.asked().len();
    repo.harness.click("search-text-again", cx);
    assert_eq!(repo.asked().len(), before + 1);
    repo.tell(vec![repo.file("a.ts", &[(0, 0, "retry")])], true, cx);
    assert_eq!(notes(&repo.harness, cx), []);
    assert_eq!(titles(&repo.harness, cx), ["retry"]);
}

#[gpui::test]
fn a_search_that_fails_says_why(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    let failure = RpcError::new(code::INTERNAL_ERROR, "a sample error");
    repo.harness
        .takod
        .fail_with(method::FILE_SEARCH_TEXT, failure);
    repo.find("r", cx);
    let shown = notes(&repo.harness, cx);
    let [Note::ErrorToTryAgain { error: shown, .. }] = shown.as_slice() else {
        panic!("{shown:?}");
    };
    assert!(shown.starts_with("tako can't search text: "), "{shown}");
}

#[gpui::test]
fn it_searches_again_when_takod_is_back(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    repo.find("retry", cx);
    lose_takod(&repo.harness, cx);
    assert_eq!(message(&repo.harness, cx), "Waiting for takod…");
    let before = repo.asked().len();
    repo.harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(repo.asked_for()[before..], [json!("retry")]);
    repo.tell(vec![repo.file("a.ts", &[(0, 0, "retry")])], true, cx);
    assert_eq!(titles(&repo.harness, cx), ["retry"]);
}

#[gpui::test]
fn with_no_session_it_says_so(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, FakeTakod::new(), true);
    press(&harness, "cmd-shift-f", cx);
    assert_eq!(message(&harness, cx), "Open a session first");
    assert_eq!(harness.calls_to(method::FILE_SEARCH_TEXT), 0);
}

#[gpui::test]
fn a_file_that_is_gone_keeps_the_palette_open(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    repo.find("retry", cx);
    repo.tell(vec![repo.file("gone.ts", &[(0, 0, "retry")])], true, cx);
    press(&repo.harness, "enter", cx);
    assert!(is_open(&repo.harness, cx));
    assert!(error(&repo.harness, cx).is_some());
}

#[gpui::test]
fn a_thousand_lines_scroll(cx: &mut TestAppContext) {
    let harness = Harness::start_with(cx, two_sessions(), true);
    let window = harness.window(cx);
    press(&harness, "cmd-shift-f", cx);
    type_text(&harness, "retry", cx);
    let files = (0..100).map(|file| FileWithText {
        folder: PathBuf::from("/Users/example/repos/api"),
        path: PathBuf::from(format!("{file}.ts")),
        repo: None,
        matches: (0..10)
            .map(|line| {
                let at = TextPlace { line, column: 0 };
                LineWithText::new(at, format!("retry {file} {line}"), iter::once(0..5))
            })
            .collect(),
    });
    harness.takod.find_text(files.collect());
    cx.run_until_parked();
    cx.simulate_keystrokes(window.into(), "up");
    cx.run_until_parked();
    assert_eq!(selected(&harness, cx).as_deref(), Some("retry 99 9"));
    let last = "palette-text-/Users/example/repos/api/99.ts:10";
    assert!(harness.is_on_screen(last, cx));
}
