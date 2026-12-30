use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use gpui::{App, AppContext, Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::diff::{FileDiff, NoText};
use tako_protocol::method;
use tako_protocol::types::SessionId;
use tako_testkit::FakeTakod;
use tempfile::TempDir;

use super::{Harness, ready_agent, session, type_in_composer};
use crate::editor::view::{EditorView, OpenInEditor};
use crate::workspace::Selection;

mod arm_cli;
mod folding;
mod ghost_prediction;
mod language_server;
mod leaving;
mod markdown;
mod menu;
mod narrow;
mod new_terminal;
mod on_disk;
#[cfg(debug_assertions)]
mod real_language_servers;
mod search;
mod shells;
mod your_lines;

struct Repo {
    harness: Harness,
    _root: TempDir,
    root: PathBuf,
    folder: PathBuf,
    worktree: PathBuf,
}

fn info(session: &str, folder: &Path, worktree: &Path) -> Value {
    json!({
        "session": session,
        "folders": [folder],
        "repos": [{"repo": "github.com/acme/api", "folder": folder}],
        "mode": "ask",
        "model": null,
        "arms": [{
            "arm": "writer",
            "agent": "claude-code",
            "repo": "github.com/acme/api",
            "worktree": worktree,
            "branch": "tako/api/writer",
            "state": "running",
            "mode": null,
            "model": null,
            "paused": null,
            "in_turn": false,
        }],
    })
}

fn tool_call(paths: &[(&Path, Option<u32>)]) -> Value {
    let locations: Vec<Value> = paths
        .iter()
        .map(|(path, line)| json!({"path": path, "line": line}))
        .collect();
    json!({
        "sessionUpdate": "tool_call",
        "toolCallId": "call-1",
        "title": "Read files",
        "kind": "read",
        "status": "completed",
        "locations": locations,
    })
}

impl Repo {
    fn open(paths: &[(&str, Option<u32>)], cx: &mut TestAppContext) -> Repo {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let (folder, worktree) = (root.join("api"), root.join("worktrees/writer"));
        fs::create_dir_all(folder.join("lib")).unwrap();
        fs::create_dir_all(worktree.join("lib")).unwrap();
        fs::write(worktree.join("lib/net.ts"), "one\ntwo\nthree\n").unwrap();
        fs::write(worktree.join("lib/time.ts"), "sleep\n").unwrap();
        let takod = FakeTakod::new();
        takod.set_sessions(vec![
            session("api", &folder.display().to_string()),
            session("web", "/Users/example/repos/web"),
        ]);
        takod.set_reply(method::SESSION_GET, info("api", &folder, &worktree));
        takod.set_reply(
            method::AGENT_LIST,
            json!({"agents": [ready_agent("claude-code")]}),
        );
        let paths: Vec<_> = paths
            .iter()
            .map(|(path, line)| (worktree.join(path), *line))
            .collect();
        let locations: Vec<_> = paths
            .iter()
            .map(|(path, line)| (path.as_path(), *line))
            .collect();
        takod.set_reply(
            method::ARM_HISTORY,
            json!({"updates": [tool_call(&locations)]}),
        );
        let harness = Harness::start_with(cx, takod, true);
        harness.click("session-api", cx);
        Repo {
            harness,
            _root: temporary,
            root,
            folder,
            worktree,
        }
    }

    fn with_two_files(cx: &mut TestAppContext) -> Repo {
        Repo::open(&[("lib/net.ts", Some(2)), ("lib/time.ts", None)], cx)
    }

    fn file(&self, path: &str) -> PathBuf {
        self.worktree.join(path)
    }

    fn on_disk(&self, path: &str) -> String {
        fs::read_to_string(self.file(path)).unwrap()
    }

    fn click(&self, selector: &'static str, cx: &mut TestAppContext) {
        self.harness.click(selector, cx);
    }

    fn sees(&self, selector: &'static str, cx: &mut TestAppContext) -> bool {
        self.harness.is_on_screen(selector, cx)
    }

    fn press(&self, keys: &str, cx: &mut TestAppContext) {
        let window = self.harness.window(cx);
        cx.simulate_keystrokes(window.into(), keys);
        cx.run_until_parked();
    }

    fn type_text(&self, text: &str, cx: &mut TestAppContext) {
        let mut window = VisualTestContext::from_window(self.harness.window(cx).into(), cx);
        window.simulate_input(text);
        cx.run_until_parked();
    }

    fn editor(&self, cx: &mut TestAppContext) -> Entity<EditorView> {
        self.harness
            .window(cx)
            .read_with(cx, |workspace, cx| {
                workspace.session_view().read(cx).editor().clone()
            })
            .unwrap()
    }

    fn open_path(&self, path: PathBuf, cx: &mut TestAppContext) {
        let file = OpenInEditor { path, at: None };
        self.harness
            .window(cx)
            .update(cx, |workspace, window, cx| {
                workspace
                    .session_view()
                    .update(cx, |view, cx| view.open_file(file, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
    }

    fn text(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| {
            let file = editor.shown_file()?;
            Some(file.text.read(cx).text().to_string())
        })
    }

    fn caret(&self, cx: &mut TestAppContext) -> (u32, u32) {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| {
            let file = editor.shown_file().expect("no file is open");
            let caret = file.text.read(cx).cursor_position();
            (caret.line, caret.character)
        })
    }

    fn unsaved(&self, cx: &mut TestAppContext) -> Vec<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| {
            let unsaved = editor.unsaved_files().into_iter();
            unsaved.map(|file| file.path.to_string()).collect()
        })
    }

    fn asks_about(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.harness
            .window(cx)
            .read_with(cx, |workspace, cx| {
                workspace.save_question().read(cx).files()
            })
            .unwrap()
    }
}

#[gpui::test]
fn a_path_in_the_thread_opens_the_file_at_its_line(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    assert!(!repo.sees("editor", cx));
    repo.click("path-0-0", cx);
    assert!(repo.sees("editor", cx));
    assert!(repo.sees("transcript", cx));
    assert_eq!(repo.text(cx).as_deref(), Some("one\ntwo\nthree\n"));
    assert_eq!(repo.caret(cx), (1, 0));
    assert!(!repo.sees("unsaved", cx));
}

#[gpui::test]
fn typing_and_saving_writes_the_file(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.type_text("new ", cx);
    assert!(repo.sees("unsaved", cx));
    assert_eq!(repo.on_disk("lib/net.ts"), "one\ntwo\nthree\n");
    repo.press("cmd-s", cx);
    assert_eq!(repo.on_disk("lib/net.ts"), "one\nnew two\nthree\n");
    assert!(!repo.sees("unsaved", cx));
    repo.type_text("er", cx);
    repo.press("cmd-s", cx);
    assert_eq!(repo.on_disk("lib/net.ts"), "one\nnew ertwo\nthree\n");
}

#[gpui::test]
fn going_back_to_the_saved_text_is_not_unsaved(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.type_text("a", cx);
    assert_eq!(repo.unsaved(cx), ["lib/net.ts"]);
    repo.press("cmd-z", cx);
    assert_eq!(repo.unsaved(cx), Vec::<String>::new());
}

#[gpui::test]
fn the_file_before_comes_back_with_its_unsaved_text(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.type_text("new ", cx);
    repo.click("path-0-1", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("sleep\n"));
    repo.press("ctrl--", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("one\nnew two\nthree\n"));
    assert_eq!(repo.caret(cx), (1, 4));
    repo.press("ctrl--", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("one\nnew two\nthree\n"));
}

#[gpui::test]
fn a_clean_file_shows_the_text_on_disk_when_you_open_it_again(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-1", cx);
    repo.click("path-0-0", cx);
    fs::write(repo.file("lib/time.ts"), "from the Writer\n").unwrap();
    repo.click("path-0-1", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("from the Writer\n"));
}

#[gpui::test]
fn ten_clean_files_and_every_unsaved_file_stay_open(cx: &mut TestAppContext) {
    let names: Vec<String> = (0..12).map(|file| format!("lib/{file}.ts")).collect();
    let paths: Vec<_> = names.iter().map(|name| (name.as_str(), None)).collect();
    let repo = Repo::open(&paths, cx);
    for name in &names {
        fs::write(repo.file(name), "text\n").unwrap();
    }
    let selectors: Vec<&'static str> = (0..12)
        .map(|place| &*Box::leak(format!("path-0-{place}").into_boxed_str()))
        .collect();
    repo.click(selectors[0], cx);
    repo.type_text("mine ", cx);
    for selector in &selectors[1..] {
        repo.click(selector, cx);
    }
    let editor = repo.editor(cx);
    let kept = cx.read_entity(&editor, |editor, _| editor.kept_files());
    assert_eq!(kept.len(), 11);
    assert_eq!(kept[0], repo.file("lib/0.ts"));
    assert_eq!(kept[1], repo.file("lib/2.ts"));
}

#[gpui::test]
fn a_file_that_changed_on_disk_is_not_overwritten(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.type_text("mine ", cx);
    fs::write(repo.file("lib/net.ts"), "from the Writer\n").unwrap();
    repo.press("cmd-s", cx);
    assert_eq!(repo.on_disk("lib/net.ts"), "from the Writer\n");
    assert!(repo.sees("disk-banner", cx));
    assert!(!repo.sees("save-failed", cx));
    assert!(repo.sees("unsaved", cx));
    assert_eq!(repo.text(cx).as_deref(), Some("one\nmine two\nthree\n"));
}

#[gpui::test]
fn a_failed_save_asks_an_agent_in_your_folder(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.type_text("mine ", cx);
    let path = repo.file("lib/net.ts");
    fs::set_permissions(&path, PermissionsExt::from_mode(0o444)).unwrap();
    repo.press("cmd-s", cx);
    assert!(!repo.sees("open-system-settings", cx));
    repo.click("ask-about-save", cx);
    let asked = &repo.harness.takod.sent(method::ERROR_ASK)[0];
    assert_eq!(asked["source"], json!({"kind": "file", "path": path}));
    assert_eq!(asked["folder"], json!(repo.folder));
    assert_eq!(
        asked["shown"]["message"],
        "tako can't save lib/net.ts: permission denied."
    );
}

#[gpui::test]
fn a_path_outside_the_folders_is_not_a_link(cx: &mut TestAppContext) {
    let repo = Repo::open(&[("../../secret.ts", None), ("lib/net.ts", None)], cx);
    fs::write(repo.root.join("secret.ts"), "secret\n").unwrap();
    assert!(!repo.sees("path-0-0", cx));
    assert!(repo.sees("path-0-1", cx));
}

#[gpui::test]
fn a_link_that_leaves_the_folders_opens_read_only(cx: &mut TestAppContext) {
    let repo = Repo::open(&[("link.ts", None)], cx);
    let outside = repo.root.join("outside.ts");
    fs::write(&outside, "library\n").unwrap();
    symlink(&outside, repo.file("link.ts")).unwrap();
    repo.click("path-0-0", cx);
    assert!(repo.sees("read-only", cx));
    repo.type_text("mine", cx);
    repo.press("cmd-s", cx);
    assert_eq!(repo.text(cx).as_deref(), Some("library\n"));
    assert_eq!(fs::read_to_string(&outside).unwrap(), "library\n");
}

#[gpui::test]
fn a_long_path_stays_inside_the_window(cx: &mut TestAppContext) {
    let path = format!("{}/net.ts", ["a-long-folder-name"; 12].join("/"));
    let repo = Repo::open(&[(&path, None)], cx);
    fs::create_dir_all(repo.file(&path).parent().unwrap()).unwrap();
    fs::write(repo.file(&path), "text\n").unwrap();
    repo.click("path-0-0", cx);
    let mut window = VisualTestContext::from_window(repo.harness.window(cx).into(), cx);
    let expand = window.debug_bounds("expand-editor").unwrap();
    let width = window.update(|window, _| window.viewport_size().width);
    assert!(expand.right() <= width, "{expand:?} in {width:?}");
}

#[gpui::test]
fn a_file_that_is_not_text_says_so(cx: &mut TestAppContext) {
    let repo = Repo::open(&[("icon.png", None), ("gone.ts", None)], cx);
    fs::write(repo.file("icon.png"), [0x89, b'P', 0, 1]).unwrap();
    repo.click("path-0-0", cx);
    assert!(repo.sees("cant-open", cx));
    assert!(repo.sees("open-in-another-app", cx));
    repo.click("path-0-1", cx);
    assert!(repo.sees("cant-open", cx));
    assert!(!repo.sees("open-in-another-app", cx));
}

#[gpui::test]
fn a_file_that_is_gone_says_so_and_asks_an_agent(cx: &mut TestAppContext) {
    let repo = Repo::open(&[("lib/gone.ts", None)], cx);
    repo.click("path-0-0", cx);
    assert!(repo.sees("cant-open", cx));
    repo.click("ask-about-open", cx);
    let asked = &repo.harness.takod.sent(method::ERROR_ASK)[0];
    let path = repo.file("lib/gone.ts");
    assert_eq!(asked["source"], json!({"kind": "file", "path": path}));
    assert_eq!(asked["folder"], json!(repo.folder));
    assert_eq!(
        asked["shown"]["message"],
        "tako can't open lib/gone.ts. It isn't there anymore. It was moved or deleted."
    );
}

#[gpui::test]
fn a_file_you_cant_read_offers_only_an_agent(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    let path = repo.file("lib/net.ts");
    fs::set_permissions(&path, PermissionsExt::from_mode(0o000)).unwrap();
    repo.click("path-0-0", cx);
    assert!(repo.sees("ask-about-open", cx));
    assert!(!repo.sees("open-system-settings", cx));
    assert!(!repo.sees("open-in-another-app", cx));
}

#[gpui::test]
fn a_folder_shows_in_finder(cx: &mut TestAppContext) {
    let repo = Repo::open(&[("lib", None)], cx);
    repo.click("path-0-0", cx);
    assert!(repo.sees("show-in-finder", cx));
    assert!(!repo.sees("ask-about-open", cx));
}

#[gpui::test]
fn expand_hides_the_thread_and_collapse_brings_it_back(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.click("expand-editor", cx);
    assert!(!repo.sees("transcript", cx));
    assert!(repo.sees("session-header", cx));
    repo.click("expand-editor", cx);
    assert!(repo.sees("transcript", cx));
}

#[gpui::test]
fn a_file_too_big_for_the_diff_opens_from_its_link(cx: &mut TestAppContext) {
    let repo = Repo::open(&[("lib/net.ts", None)], cx);
    let takod = &repo.harness.takod;
    takod.set_diff(
        &repo.worktree,
        "lib/time.ts",
        FileDiff {
            no_text: Some(NoText::TooBig),
            revision: 1,
            ..FileDiff::default()
        },
    );
    let listed = json!({
        "worktree": repo.worktree,
        "session": "api",
        "repo": "github.com/acme/api",
        "arms": ["writer"],
        "branch": "tako/api",
        "base": "a",
        "head": "b",
        "files": [{
            "path": "lib/time.ts",
            "old_path": null,
            "status": "modified",
            "added": 9,
            "removed": 1,
            "uncommitted": true,
            "revision": 1,
        }],
        "more_files": 0,
        "revision": 1,
        "watching": "events",
        "read_at": "2026-12-21T12:04:00Z",
    });
    takod.notify_app(method::WORKTREE_CHANGED, Some(listed));
    cx.run_until_parked();
    let link = format!("open-in-the-editor-{}", repo.file("lib/time.ts").display());
    repo.click(Box::leak(link.into_boxed_str()), cx);
    assert_eq!(repo.text(cx).as_deref(), Some("sleep\n"));
}
