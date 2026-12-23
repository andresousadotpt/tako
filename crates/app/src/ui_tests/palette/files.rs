use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, method};
use tako_testkit::FakeTakod;
use tempfile::TempDir;

use super::super::{Harness, session};
use super::{
    composer_text, error, headings, is_open, lose_takod, press, read_palette, selected, titles,
    type_text,
};
use crate::palette::rows::{Note, Pick};
use crate::palette::view::{PickRow, WAIT_FOR_FILES};
use crate::workspace::Selection;

struct Repo {
    harness: Harness,
    _root: TempDir,
    folder: PathBuf,
}

impl Repo {
    fn with(files: &[&str], cx: &mut TestAppContext) -> Repo {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap().join("api");
        for file in files {
            let path = folder.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "one\n").unwrap();
        }
        let takod = FakeTakod::new();
        takod.set_sessions(vec![session("api", &folder.display().to_string())]);
        takod.set_reply(method::FILE_FIND, found(&folder, files, &[]));
        takod.set_reply(method::SESSION_GET, info(&folder));
        Repo {
            harness: Harness::start_with(cx, takod, true),
            _root: root,
            folder,
        }
    }

    fn search(&self, text: &str, cx: &mut TestAppContext) {
        press(&self.harness, "cmd-k", cx);
        type_text(&self.harness, text, cx);
    }

    fn type_and_press_enter_at_once(&self, text: &str, cx: &mut TestAppContext) {
        press(&self.harness, "cmd-k", cx);
        self.harness
            .window(cx)
            .update(cx, |workspace, window, cx| {
                let palette = workspace.palette().unwrap().clone();
                palette.update(cx, |palette, cx| palette.type_text(text, window, cx));
                window.dispatch_action(Box::new(PickRow), cx);
            })
            .unwrap();
        cx.run_until_parked();
    }

    fn open_file(&self, cx: &mut TestAppContext) -> Option<PathBuf> {
        self.harness
            .window(cx)
            .read_with(cx, |workspace, cx| {
                let editor = workspace.session_view().read(cx).editor().read(cx);
                editor.shown_file().map(|file| file.key.path.clone())
            })
            .unwrap()
    }

    fn asked(&self) -> Vec<Value> {
        let sent = self.harness.takod.sent(method::FILE_FIND);
        sent.into_iter()
            .map(|params| params["query"].clone())
            .collect()
    }

    fn notes(&self, cx: &mut TestAppContext) -> Vec<Note> {
        read_palette(&self.harness, cx, |palette, _| {
            let groups = palette.groups().iter();
            groups.flat_map(|group| group.notes.clone()).collect()
        })
    }
}

fn info(folder: &Path) -> Value {
    json!({
        "session": "api",
        "folders": [folder],
        "repos": [],
        "mode": "ask",
        "model": null,
        "arms": [],
    })
}

fn found(folder: &Path, files: &[&str], failed: &[&str]) -> Value {
    let files: Vec<Value> = files
        .iter()
        .map(|path| json!({"folder": folder, "path": path, "repo": "github.com/acme/api"}))
        .collect();
    json!({"files": files, "failed": failed, "cut_short": []})
}

#[gpui::test]
fn files_come_last_and_keep_the_selected_row(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/bots.ts"], cx);
    repo.search("bots", cx);
    assert_eq!(
        headings(&repo.harness, cx),
        ["Pages", "New session", "Files"]
    );
    assert_eq!(selected(&repo.harness, cx).as_deref(), Some("Go to Bots"));
    assert_eq!(
        repo.harness.takod.sent(method::FILE_FIND)[0],
        json!({"session": "api", "query": "b", "limit": 10})
    );
}

#[gpui::test]
fn enter_opens_a_file_of_the_newest_session_in_the_editor(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/client.ts"], cx);
    assert_eq!(repo.harness.selection(cx), Selection::Home);
    repo.search("client", cx);
    press(&repo.harness, "up", cx);
    assert_eq!(
        selected(&repo.harness, cx).as_deref(),
        Some("src/client.ts")
    );
    press(&repo.harness, "enter", cx);
    assert!(!is_open(&repo.harness, cx));
    assert_eq!(
        repo.harness.selection(cx),
        Selection::Session(SessionId("api".to_string()))
    );
    assert_eq!(repo.open_file(cx), Some(repo.folder.join("src/client.ts")));
    assert_eq!(composer_text(&repo.harness, cx), "");
}

#[gpui::test]
fn the_exact_name_of_a_file_selects_it(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/bots.ts", "src/bots.test.ts"], cx);
    for name in ["bots.ts", "src/bots.ts", "Bots.TS"] {
        repo.search(name, cx);
        let shown = selected(&repo.harness, cx);
        assert_eq!(shown.as_deref(), Some("src/bots.ts"), "{name}");
        press(&repo.harness, "cmd-k", cx);
    }
}

#[gpui::test]
fn a_row_with_the_exact_name_stays_selected_over_a_file(cx: &mut TestAppContext) {
    let repo = Repo::with(&["api"], cx);
    repo.search("api", cx);
    assert_eq!(selected(&repo.harness, cx).as_deref(), Some("api"));
    assert!(read_palette(&repo.harness, cx, |palette, _| {
        let row = palette.selected_row().unwrap();
        matches!(row.pick, Pick::Repo(_) | Pick::Session(_))
    }));
}

#[gpui::test]
fn a_file_that_is_gone_keeps_the_palette_open(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/client.ts"], cx);
    repo.search("client", cx);
    fs::remove_file(repo.folder.join("src/client.ts")).unwrap();
    press(&repo.harness, "up enter", cx);
    assert!(is_open(&repo.harness, cx));
    assert_eq!(
        error(&repo.harness, cx).as_deref(),
        Some("This file is gone")
    );
    assert_eq!(repo.open_file(cx), None);
}

#[gpui::test]
fn only_the_newest_text_is_asked_after_an_answer(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/client.ts"], cx);
    press(&repo.harness, "cmd-k", cx);
    repo.harness
        .window(cx)
        .update(cx, |workspace, window, cx| {
            let palette = workspace.palette().unwrap().clone();
            palette.update(cx, |palette, cx| {
                for text in ["c", "cl", "cli"] {
                    palette.type_text(text, window, cx);
                }
            });
        })
        .unwrap();
    assert_eq!(repo.notes(cx), [Note::Info("Finding files…".to_string())]);
    cx.run_until_parked();
    assert_eq!(repo.asked(), ["c", "cli"]);
    assert!(titles(&repo.harness, cx).contains(&"src/client.ts".to_string()));
}

#[gpui::test]
fn a_fast_enter_waits_for_the_files(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/client.ts"], cx);
    repo.type_and_press_enter_at_once("client.ts", cx);
    assert_eq!(repo.open_file(cx), Some(repo.folder.join("src/client.ts")));
    assert_eq!(repo.harness.calls_to(method::SESSION_OPEN), 0);
}

#[gpui::test]
fn a_fast_enter_starts_a_task_that_names_no_file(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/fixtures/login.ts"], cx);
    repo.type_and_press_enter_at_once("fix logout", cx);
    assert_eq!(repo.open_file(cx), None);
    assert_eq!(repo.harness.calls_to(method::SESSION_OPEN), 1);
}

#[gpui::test]
fn enter_waits_only_100_ms_for_the_files(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/client.ts"], cx);
    repo.harness.takod.close_on(method::FILE_FIND);
    repo.type_and_press_enter_at_once("client.ts", cx);
    assert_eq!(repo.harness.calls_to(method::SESSION_OPEN), 0);
    cx.executor().advance_clock(WAIT_FOR_FILES);
    cx.run_until_parked();
    assert_eq!(repo.harness.calls_to(method::SESSION_OPEN), 1);
}

#[gpui::test]
fn an_error_shows_in_the_files_group(cx: &mut TestAppContext) {
    let repo = Repo::with(&[], cx);
    let refused = RpcError::internal("the disk is slow");
    repo.harness.takod.fail_with(method::FILE_FIND, refused);
    repo.search("client", cx);
    let shown = "tako can't search files: the disk is slow".to_string();
    assert_eq!(repo.notes(cx), [Note::Error(shown)]);
    assert!(repo.harness.is_on_screen("palette-error-note", cx));
}

#[gpui::test]
fn a_folder_tako_cant_read_shows_under_the_files(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/client.ts"], cx);
    let answer = found(&repo.folder, &["src/client.ts"], &["/srv/web"]);
    repo.harness.takod.set_reply(method::FILE_FIND, answer);
    repo.search("client", cx);
    assert_eq!(
        repo.notes(cx),
        [Note::Error("tako can't read /srv/web".to_string())]
    );
    assert!(titles(&repo.harness, cx).contains(&"src/client.ts".to_string()));
}

#[gpui::test]
fn a_folder_tako_searches_in_part_shows_under_the_files(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/client.ts"], cx);
    let mut answer = found(&repo.folder, &["src/client.ts"], &[]);
    answer["cut_short"] = json!(["/srv/web"]);
    repo.harness.takod.set_reply(method::FILE_FIND, answer);
    repo.search("client", cx);
    let shown = "web has more than 500,000 files, so tako searches only some of them";
    assert_eq!(repo.notes(cx), [Note::CutShort(shown.to_string())]);
    assert!(repo.harness.is_on_screen("palette-cut-short-note", cx));
    assert!(titles(&repo.harness, cx).contains(&"src/client.ts".to_string()));
}

#[gpui::test]
fn files_wait_for_takod_and_come_back_with_it(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/client.ts"], cx);
    lose_takod(&repo.harness, cx);
    repo.search("client", cx);
    let last = |cx: &mut TestAppContext| titles(&repo.harness, cx).pop();
    assert_eq!(last(cx).as_deref(), Some("Files in api"));
    assert_eq!(selected(&repo.harness, cx), None);
    repo.harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(last(cx).as_deref(), Some("src/client.ts"));
}

#[gpui::test]
fn with_nothing_typed_or_no_session_no_files_are_asked_for(cx: &mut TestAppContext) {
    let repo = Repo::with(&["src/client.ts"], cx);
    repo.search("c", cx);
    press(&repo.harness, "escape", cx);
    assert!(!headings(&repo.harness, cx).contains(&"Files".to_string()));
    press(&repo.harness, "escape", cx);
    assert_eq!(repo.asked(), ["c"]);

    let empty = Harness::start(cx);
    press(&empty, "cmd-k", cx);
    type_text(&empty, "client", cx);
    assert_eq!(empty.calls_to(method::FILE_FIND), 0);
}
