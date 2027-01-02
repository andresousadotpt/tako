use std::time::Duration;

use gpui::{Bounds, Keystroke, Modifiers, Pixels, Point};
use gpui_component::input::Position;
use tako_protocol::RpcError;
use tako_protocol::language_server::{
    FilePlace, LanguageServer, LineSpan, PlaceKind, RUST_ANALYZER_TOML, TextPlace,
};

use super::*;
use crate::link_state::LinkState;
use crate::shell;

mod calls;
mod cards;
mod colors;
mod completion;
mod definition;
mod edits;
mod hints;
mod hover;
mod list;
mod menu;
mod palette;
mod plain_folder;
mod problems;
mod renames;
mod repo_symbols;
mod same_symbol;
mod scratch_folder;
mod signature;
mod symbols;
mod sync;

const RETRY: &str = "src/retry.rs";
const RETRY_TEXT: &str = "// 🐙 é\nfn delay() {}\nfn main() {\n    /* é */ delay();\n}\n";
const CALL_IN_RUST: &str = "/* é */ delay";
const NET: &str = "lib/net.ts";
const NET_TEXT: &str = "import { sleep } from \"./time\"\n\nawait sleep(200)\n";
const TIME: &str = "lib/time.ts";
const TIME_TEXT: &str = "// 🐙\n/* é */ export function sleep(ms: number) {}\n";
const INSTALL_RUST: &str = "rustup component add rust-analyzer";
const PATHS: [(&str, Option<u32>); 3] = [(RETRY, None), (NET, None), (TIME, None)];
const RUST_FILE: &str = "path-0-0";
const TYPESCRIPT_FILE: &str = "path-0-1";
const BUTTON: &str = "language-server-button";

fn server(worktree: &Path, language: &str, state: &str) -> Value {
    json!({
        "worktree": worktree,
        "language": language,
        "program": if language == "rust" { "rust-analyzer" } else { "tsc" },
        "state": state,
        "reason": null,
        "file": null,
        "install": null,
        "repo_code": false,
    })
}

fn changed(mut value: Value, key: &str, to: impl Into<Value>) -> Value {
    value[key] = to.into();
    value
}

impl Repo {
    fn with_a_server(language: &str, state: &str, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::open(&PATHS, cx);
        fs::create_dir_all(repo.file("src")).unwrap();
        fs::write(repo.file(RETRY), RETRY_TEXT).unwrap();
        fs::write(repo.file(NET), NET_TEXT).unwrap();
        fs::write(repo.file(TIME), TIME_TEXT).unwrap();
        let first = server(&repo.worktree, language, state);
        repo.harness
            .takod
            .set_reply(method::LANGUAGE_SERVER_OPEN, first);
        let file = if language == "rust" {
            RUST_FILE
        } else {
            TYPESCRIPT_FILE
        };
        repo.click(file, cx);
        repo
    }

    fn place(&self, path: &str, line: u32, column: u32) -> FilePlace {
        let text = fs::read_to_string(self.file(path)).unwrap();
        let text = text.lines().nth(line as usize).unwrap().to_string();
        let name = text[column as usize..].chars();
        let length = name.take_while(|letter| letter.is_alphanumeric()).count() as u32;
        let indent = (text.len() - text.trim_start().len()) as u32;
        FilePlace {
            path: self.file(path),
            at: TextPlace { line, column },
            text: text.trim_start().to_string(),
            name: LineSpan {
                start: column - indent,
                end: column - indent + length,
            },
        }
    }

    fn finds(&self, kind: PlaceKind, places: &[(&str, u32, u32)]) {
        let places = places.iter();
        let places = places.map(|(path, line, column)| self.place(path, *line, *column));
        self.harness.takod.set_places(kind, places.collect());
    }

    fn rust_server(&self, state: &str) -> Value {
        server(&self.worktree, "rust", state)
    }

    fn server_is(&self, server: Value, cx: &mut TestAppContext) {
        let takod = &self.harness.takod;
        takod.notify_app(method::LANGUAGE_SERVER_CHANGED, Some(server));
        cx.run_until_parked();
    }

    fn list(&self, cx: &mut TestAppContext) -> Option<Vec<String>> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.list_text())
    }

    fn hover_card_place(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.hover_card_place())
    }

    fn status(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| editor.status_text(cx))
    }

    fn card_title(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.card_title())
    }

    fn sent(&self, method: &str) -> Vec<Value> {
        self.harness.takod.sent(method)
    }

    fn place_of(&self, text: &str, cx: &mut TestAppContext) -> Point<Pixels> {
        self.bounds_of(text, cx).center()
    }

    fn bounds_of(&self, text: &str, cx: &mut TestAppContext) -> Bounds<Pixels> {
        let start = self.text(cx).unwrap().find(text).unwrap();
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| {
            let file = editor.shown_file().unwrap();
            let state = file.text.read(cx);
            state.range_to_bounds(&(start..start + text.len())).unwrap()
        })
    }

    fn mouse(&self, cx: &mut TestAppContext, act: impl FnOnce(&mut VisualTestContext)) {
        let mut window = VisualTestContext::from_window(self.harness.window(cx).into(), cx);
        act(&mut window);
        cx.run_until_parked();
    }

    fn type_and_wait(&self, text: &str, cx: &mut TestAppContext) {
        for letter in text.chars() {
            self.type_text(&letter.to_string(), cx);
            self.wait_for_the_answers(cx);
        }
    }

    fn press_and_wait(&self, keys: &str, cx: &mut TestAppContext) {
        self.press(keys, cx);
        self.wait_for_the_answers(cx);
    }

    fn press_at_once(&self, keys: &[&'static str], cx: &mut TestAppContext) {
        let window = self.harness.window(cx);
        for key in keys {
            let key = Keystroke::parse(key).unwrap().with_simulated_ime();
            window
                .update(cx, |_, window, cx| window.dispatch_keystroke(key, cx))
                .unwrap();
        }
    }

    fn wait_for_the_answers(&self, cx: &mut TestAppContext) {
        for _ in 0..2 {
            cx.executor().advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
        }
    }

    fn reason(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.reason_text())
    }

    fn rest_on(&self, text: &str, cx: &mut TestAppContext) {
        let place = self.place_of(text, cx);
        self.mouse(cx, |window| {
            window.simulate_mouse_move(place, None, Modifiers::default())
        });
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn each_state_shows_its_words_in_the_status_line(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "ask", cx);
    let asks = "rust-analyzer is off until you choose";
    assert_eq!(repo.status(cx).as_deref(), Some(asks));
    assert!(repo.sees(BUTTON, cx));
    let off = |reason: &str| changed(repo.rust_server("off"), "reason", reason);
    let toml = changed(off("rust_analyzer_toml"), "file", RUST_ANALYZER_TOML);
    let program = changed(off("repo_program"), "file", "native/.cargo/config.toml");
    let missing = changed(repo.rust_server("not_installed"), "install", INSTALL_RUST);
    let failed = changed(repo.rust_server("failed"), "reason", "out of memory");
    let changed_file = changed(repo.rust_server("changed"), "file", "rust-toolchain.toml");
    let states = [
        (off("your_choice"), "rust-analyzer is off", true),
        (
            off("arms_worktree"),
            "rust-analyzer is off in worktrees",
            true,
        ),
        (
            off("untrusted"),
            "rust-analyzer is off until you trust this repo",
            true,
        ),
        (
            toml,
            "rust-analyzer is off. This repo's rust-analyzer.toml can run its code",
            true,
        ),
        (
            program,
            "rust-analyzer is off. This repo's .cargo/config.toml can run its code",
            true,
        ),
        (
            changed_file,
            "rust-analyzer is off. rust-toolchain.toml changed",
            true,
        ),
        (missing, "rust-analyzer isn't installed", true),
        (
            repo.rust_server("starting"),
            "rust-analyzer is reading the repo…",
            false,
        ),
        (
            repo.rust_server("running"),
            "No problems · cargo check is off",
            false,
        ),
        (
            repo.rust_server("stopped"),
            "rust-analyzer stopped to save memory. It starts again when you use it",
            false,
        ),
        (failed, "rust-analyzer stopped: out of memory", true),
    ];
    for (server, words, has_a_button) in states {
        repo.server_is(server, cx);
        assert_eq!(repo.status(cx).as_deref(), Some(words));
        assert_eq!(repo.sees(BUTTON, cx), has_a_button, "{words}");
    }
}

#[gpui::test]
fn the_state_of_another_server_changes_nothing(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    assert_eq!(repo.status(cx).as_deref(), Some("No problems"));
    repo.server_is(repo.rust_server("failed"), cx);
    let elsewhere = server(&repo.folder, "typescript", "failed");
    repo.server_is(elsewhere, cx);
    assert_eq!(repo.status(cx).as_deref(), Some("No problems"));
}

#[gpui::test]
fn the_status_line_names_the_arm_that_changed_a_program_file(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    let update = json!({
        "sessionUpdate": "tool_call",
        "toolCallId": "edit-1",
        "title": "Edit rust-toolchain.toml",
        "kind": "edit",
        "status": "completed",
        "locations": [{"path": repo.file("rust-toolchain.toml")}],
    });
    let update = json!({"arm": "writer", "update": update});
    repo.harness
        .takod
        .notify_app(method::ARM_UPDATE, Some(update));
    let changed_file = changed(repo.rust_server("changed"), "file", "rust-toolchain.toml");
    repo.server_is(changed_file, cx);
    assert_eq!(
        repo.status(cx).as_deref(),
        Some("rust-analyzer is off. writer changed rust-toolchain.toml")
    );
}

#[gpui::test]
fn a_text_takod_refuses_shows_only_the_caret(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    assert_eq!(repo.sent(method::LANGUAGE_SERVER_OPEN).len(), 1);
    assert_eq!(repo.status(cx), None);
    repo.type_text("still works ", cx);
    assert!(repo.sees("unsaved", cx));
}

#[gpui::test]
fn copy_puts_the_install_command_on_the_clipboard(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "ask", cx);
    let missing = changed(repo.rust_server("not_installed"), "install", INSTALL_RUST);
    repo.server_is(missing, cx);
    repo.click(BUTTON, cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(INSTALL_RUST));
}

#[gpui::test]
fn try_again_starts_a_failed_server(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "failed", cx);
    let starting = repo.rust_server("starting");
    repo.harness
        .takod
        .set_reply(method::LANGUAGE_SERVER_START, starting);
    repo.click(BUTTON, cx);
    let asked = json!({"worktree": repo.worktree, "language": "rust"});
    assert_eq!(repo.sent(method::LANGUAGE_SERVER_START), [asked]);
    assert_eq!(
        repo.status(cx).as_deref(),
        Some("rust-analyzer is reading the repo…")
    );
}

#[gpui::test]
fn review_shows_the_trust_question_next_to_the_editor(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "off", cx);
    let untrusted = changed(repo.rust_server("off"), "reason", "untrusted");
    repo.server_is(untrusted, cx);
    let report = json!({
        "folder": repo.folder,
        "repo": "github.com/acme/api",
        "state": "untrusted",
        "digest": "one",
        "items": [],
        "changes": [],
    });
    repo.harness
        .takod
        .set_repo_trust_report(serde_json::from_value(report).unwrap());
    let editor = repo.editor(cx);
    editor.update(cx, |editor, cx| editor.toggle_expand(cx));
    cx.run_until_parked();
    repo.click(BUTTON, cx);
    let is_expanded = cx.read_entity(&editor, |editor, _| editor.is_expanded());
    assert!(!is_expanded);
    let asks = cx.update(|cx| {
        let connection = shell::connection(cx);
        let reports = connection.read(cx).trust_reports();
        reports
            .open_folder(std::slice::from_ref(&repo.folder))
            .is_some()
    });
    assert!(asks);
}

#[gpui::test]
fn the_text_opens_again_when_takod_is_back(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.harness.set_reachable(false);
    repo.harness.takod.close();
    cx.run_until_parked();
    assert_eq!(repo.status(cx).as_deref(), Some("Waiting for takod…"));
    repo.type_text("mine ", cx);
    let opened_before = repo.sent(method::LANGUAGE_SERVER_OPEN).len();
    repo.harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(repo.harness.state(cx), LinkState::Connected);
    let opened = repo.sent(method::LANGUAGE_SERVER_OPEN);
    assert!(opened.len() > opened_before);
    assert_eq!(opened.last().unwrap()["text"], repo.text(cx).unwrap());
    assert_eq!(
        repo.status(cx).as_deref(),
        Some("No problems · cargo check is off")
    );
}

fn answered(server: &Value) -> LanguageServer {
    serde_json::from_value(server.clone()).unwrap()
}

fn not_ready(server: &Value) -> RpcError {
    RpcError::language_server_not_ready(&answered(server))
}
