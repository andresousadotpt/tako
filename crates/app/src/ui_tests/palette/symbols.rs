use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::language_server::{
    Language, LanguageServer, LanguageServerFoundSymbols, RepoSymbol, SearchedServer, ServerState,
    SymbolKind, TextPlace,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::super::Harness;
use super::text::Repo;
use super::{
    error, headings, hints, is_open, lose_takod, message, notes, press, read_palette, selected,
    titles, type_text,
};
use crate::palette::rows::{Again, Note};
use crate::palette::view::PAUSE_IN_TYPING;
use crate::ui_tests::shortcut::use_another_app;
use crate::workspace::Selection;

const FIND_SYMBOLS: &str = method::LANGUAGE_SERVER_FIND_SYMBOLS;
const STOPPED: &str = "rust-analyzer stopped, so no symbols from api show.";
const BESIDE_THE_HEADING: &str = "palette-beside-the-heading";

impl Repo {
    fn with_symbols(names: &[&str], cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with(&[("a.rs", "fn retry() {}\nfn retry_after() {}\n")], cx);
        repo.finds(names, ServerState::Running);
        repo
    }

    fn server(&self, state: ServerState) -> LanguageServer {
        LanguageServer {
            worktree: self.folder.clone(),
            language: Language::Rust,
            program: "rust-analyzer".to_string(),
            state,
            reason: None,
            file: None,
            install: None,
            repo_code: false,
        }
    }

    fn finds(&self, names: &[&str], state: ServerState) {
        let symbols = names.iter().enumerate().map(|(line, name)| RepoSymbol {
            name: name.to_string(),
            kind: SymbolKind::Function,
            path: self.folder.join("a.rs"),
            at: TextPlace {
                line: line as u32,
                column: 3,
            },
        });
        self.harness
            .takod
            .set_found_symbols(LanguageServerFoundSymbols {
                symbols: symbols.collect(),
                servers: vec![SearchedServer {
                    server: self.server(state),
                    folder: self.folder.clone(),
                    repo: Some(RepoId("example.com/acme/api".to_string())),
                    no_answer: false,
                }],
            });
    }

    fn open_from_the_palette(&self, cx: &mut TestAppContext) {
        press(&self.harness, "cmd-k", cx);
        press(&self.harness, "cmd-t", cx);
    }

    fn find_symbols(&self, text: &str, cx: &mut TestAppContext) {
        self.open_from_the_palette(cx);
        type_text(&self.harness, text, cx);
        pause(cx);
    }

    fn queries(&self) -> Vec<Value> {
        let sent = self.harness.takod.sent(FIND_SYMBOLS).into_iter();
        sent.map(|params| params["query"].clone()).collect()
    }

    fn server_is(&self, state: ServerState, cx: &mut TestAppContext) {
        let takod = &self.harness.takod;
        let server = json!(self.server(state));
        takod.notify_app(method::LANGUAGE_SERVER_CHANGED, Some(server));
        cx.run_until_parked();
    }
}

fn pause(cx: &mut TestAppContext) {
    cx.executor().advance_clock(PAUSE_IN_TYPING);
    cx.run_until_parked();
}

fn query(harness: &Harness, cx: &mut TestAppContext) -> String {
    read_palette(harness, cx, |palette, cx| palette.query(cx))
}

#[gpui::test]
fn enter_opens_the_file_at_the_symbol(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&["retry", "retry_after"], cx);
    repo.find_symbols("retry", cx);
    let sent = repo.harness.takod.sent(FIND_SYMBOLS);
    let asked = json!({ "session": "api", "query": "retry" });
    assert_eq!(sent.last().unwrap(), &asked);
    assert_eq!(headings(&repo.harness, cx), ["Symbols"]);
    assert_eq!(titles(&repo.harness, cx), ["retry", "retry_after"]);
    assert_eq!(hints(&repo.harness, cx), ["↑↓ move", "↵ open"]);
    assert!(!repo.harness.is_on_screen(BESIDE_THE_HEADING, cx));
    press(&repo.harness, "down", cx);
    press(&repo.harness, "enter", cx);
    assert!(!is_open(&repo.harness, cx));
    let api = Selection::Session(SessionId("api".to_string()));
    assert_eq!(repo.harness.selection(cx), api);
    assert_eq!(repo.caret(cx), Some((repo.folder.join("a.rs"), 1, 3)));
}

#[gpui::test]
fn it_asks_once_for_each_pause(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&[], cx);
    repo.open_from_the_palette(cx);
    assert_eq!(repo.queries(), [json!("")]);
    for letter in ["r", "e", "t"] {
        type_text(&repo.harness, letter, cx);
        cx.executor().advance_clock(PAUSE_IN_TYPING / 2);
        cx.run_until_parked();
    }
    assert_eq!(repo.queries(), [json!("")]);
    assert_eq!(message(&repo.harness, cx), "Finding symbols…");
    assert!(repo.harness.is_on_screen("palette-finding", cx));
    pause(cx);
    assert_eq!(repo.queries(), [json!(""), json!("ret")]);
    pause(cx);
    assert_eq!(repo.queries().len(), 2);
    assert_eq!(repo.harness.calls_to(method::FILE_FIND), 0);
}

#[gpui::test]
fn before_you_type_it_says_where_tako_looks(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&[], cx);
    repo.open_from_the_palette(cx);
    let title = "Type the name of a function, a type, or a constant.";
    assert_eq!(message(&repo.harness, cx), title);
    assert!(repo.harness.is_on_screen("palette-message", cx));
    assert_eq!(hints(&repo.harness, cx), ["Esc close"]);
    assert_eq!(repo.harness.calls_to(method::FILE_FIND), 0);
    press(&repo.harness, "enter", cx);
    assert!(is_open(&repo.harness, cx));
    press(&repo.harness, "escape", cx);
    assert!(!is_open(&repo.harness, cx));
}

#[gpui::test]
fn enter_waits_for_the_symbols_of_what_you_typed(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&["ret"], cx);
    repo.find_symbols("ret", cx);
    repo.finds(&["retry_after", "retry"], ServerState::Running);
    type_text(&repo.harness, "ry", cx);
    assert_eq!(selected(&repo.harness, cx).as_deref(), Some("ret"));
    press(&repo.harness, "enter", cx);
    assert!(is_open(&repo.harness, cx));
    pause(cx);
    assert!(!is_open(&repo.harness, cx));
    assert_eq!(repo.caret(cx), Some((repo.folder.join("a.rs"), 0, 3)));
}

#[gpui::test]
fn an_enter_that_found_nothing_opens_nothing_later(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&[], cx);
    repo.open_from_the_palette(cx);
    type_text(&repo.harness, "retry", cx);
    press(&repo.harness, "enter", cx);
    pause(cx);
    assert_eq!(message(&repo.harness, cx), "No symbol matches “retry”");
    repo.finds(&["retry"], ServerState::Running);
    repo.server_is(ServerState::Running, cx);
    pause(cx);
    assert_eq!(titles(&repo.harness, cx), ["retry"]);
    assert!(is_open(&repo.harness, cx));
}

#[gpui::test]
fn new_text_selects_the_first_symbol_again(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&["retry", "retry_after"], cx);
    repo.find_symbols("ret", cx);
    press(&repo.harness, "down", cx);
    repo.finds(&["retry_later", "retry"], ServerState::Running);
    type_text(&repo.harness, "ry", cx);
    pause(cx);
    assert_eq!(selected(&repo.harness, cx).as_deref(), Some("retry_later"));
}

#[gpui::test]
fn a_server_that_is_ready_adds_its_symbols_and_your_row_stays(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&["retry", "retry_after"], cx);
    repo.finds(&["retry", "retry_after"], ServerState::Starting);
    repo.find_symbols("retry", cx);
    let reading = Note::Detail("rust-analyzer is reading api…".to_string());
    assert_eq!(notes(&repo.harness, cx), [reading]);
    press(&repo.harness, "down", cx);
    repo.finds(&["retry", "retry_after", "retry_new"], ServerState::Running);
    repo.server_is(ServerState::Running, cx);
    pause(cx);
    assert_eq!(notes(&repo.harness, cx), []);
    assert_eq!(titles(&repo.harness, cx).len(), 3);
    assert_eq!(selected(&repo.harness, cx).as_deref(), Some("retry_after"));
}

#[gpui::test]
fn a_server_that_stopped_to_save_memory_starts_again(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&[], cx);
    repo.finds(&["retry"], ServerState::Stopped);
    repo.find_symbols("retry", cx);
    let [Note::StoppedServer { detail, .. }] = &notes(&repo.harness, cx)[..] else {
        panic!("it doesn't say that the server stopped");
    };
    assert!(detail.starts_with("rust-analyzer stopped to save memory, "));
    let again = format!("start-rust-analyzer-again-{}", repo.folder.display());
    repo.harness.click(again.leak(), cx);
    let started = json!({ "worktree": repo.folder, "language": "rust" });
    let sent = repo.harness.takod.sent(method::LANGUAGE_SERVER_START);
    assert_eq!(sent, [started]);
}

#[gpui::test]
fn try_again_starts_the_server_that_failed(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&[], cx);
    repo.finds(&["retry"], ServerState::Failed);
    repo.find_symbols("retry", cx);
    let [Note::ErrorToTryAgain { error, again }] = &notes(&repo.harness, cx)[..] else {
        panic!("no error shows");
    };
    assert_eq!(error, STOPPED);
    assert!(matches!(again, Again::Server(_)));
    repo.harness.takod.set_reply(
        method::LANGUAGE_SERVER_START,
        json!(repo.server(ServerState::Starting)),
    );
    repo.finds(&["retry"], ServerState::Starting);
    let again = format!("start-rust-analyzer-again-{}", repo.folder.display());
    repo.harness.click(again.leak(), cx);
    pause(cx);
    let started = json!({ "worktree": repo.folder, "language": "rust" });
    let sent = repo.harness.takod.sent(method::LANGUAGE_SERVER_START);
    assert_eq!(sent, [started]);
    let reading = Note::Detail("rust-analyzer is reading api…".to_string());
    assert_eq!(notes(&repo.harness, cx), [reading]);
}

#[gpui::test]
fn a_server_that_cant_start_says_why(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&[], cx);
    repo.finds(&["retry"], ServerState::Stopped);
    repo.find_symbols("retry", cx);
    let failure = RpcError::new(code::INTERNAL_ERROR, "a sample error");
    let takod = &repo.harness.takod;
    takod.fail_with(method::LANGUAGE_SERVER_START, failure);
    let again = format!("start-rust-analyzer-again-{}", repo.folder.display());
    repo.harness.click(again.leak(), cx);
    pause(cx);
    let shown = error(&repo.harness, cx).unwrap();
    let start = "tako can't start rust-analyzer: ";
    assert!(shown.starts_with(start), "{shown}");
}

#[gpui::test]
fn a_search_that_fails_offers_another_try(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&["retry"], cx);
    let failure = RpcError::new(code::INTERNAL_ERROR, "a sample error");
    repo.harness.takod.fail_with(FIND_SYMBOLS, failure);
    repo.find_symbols("retry", cx);
    let [Note::ErrorToTryAgain { error, .. }] = &notes(&repo.harness, cx)[..] else {
        panic!("no error shows");
    };
    assert!(error.starts_with("tako can't find symbols: "), "{error}");
    repo.harness.takod.answer_again(FIND_SYMBOLS);
    repo.harness.click("search-symbols-again", cx);
    pause(cx);
    assert_eq!(titles(&repo.harness, cx), ["retry"]);
}

#[gpui::test]
fn a_failed_search_runs_again_when_you_come_back_to_the_window(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&["retry"], cx);
    let failure = RpcError::new(code::INTERNAL_ERROR, "a sample error");
    repo.harness.takod.fail_with(FIND_SYMBOLS, failure);
    repo.find_symbols("retry", cx);
    assert_eq!(titles(&repo.harness, cx), Vec::<String>::new());
    repo.harness.takod.answer_again(FIND_SYMBOLS);
    use_another_app(&repo.harness, cx);
    let window = repo.harness.window(cx);
    window
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    pause(cx);
    assert_eq!(titles(&repo.harness, cx), ["retry"]);
}

#[gpui::test]
fn cmd_k_shows_the_first_symbols_with_no_total(cx: &mut TestAppContext) {
    let names = ["retry", "retry1", "retry2", "retry3", "retry4", "retry5"];
    let repo = Repo::with_symbols(&names, cx);
    press(&repo.harness, "cmd-k", cx);
    pause(cx);
    assert_eq!(repo.queries(), Vec::<Value>::new());
    type_text(&repo.harness, "retry", cx);
    pause(cx);
    assert_eq!(headings(&repo.harness, cx), ["New session", "Symbols"]);
    let symbols = read_palette(&repo.harness, cx, |palette, _| palette.groups()[1].clone());
    assert_eq!((symbols.rows.len(), symbols.count), (5, None));
    assert_eq!(symbols.more, Some("⌘T shows more"));
    assert!(repo.harness.is_on_screen(BESIDE_THE_HEADING, cx));
    let new_session = selected(&repo.harness, cx).unwrap();
    assert!(new_session.starts_with("New session"), "{new_session}");
    press(&repo.harness, "cmd-t", cx);
    assert_eq!(query(&repo.harness, cx), "retry");
    assert_eq!(titles(&repo.harness, cx), names);
    assert_eq!(repo.queries(), [json!("retry")]);
    press(&repo.harness, "cmd-t", cx);
    assert!(is_open(&repo.harness, cx));
}

#[gpui::test]
fn text_search_and_symbols_keep_your_text(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&["retry"], cx);
    repo.find_symbols("retry", cx);
    press(&repo.harness, "cmd-shift-f", cx);
    assert_eq!(query(&repo.harness, cx), "retry");
    assert!(repo.harness.is_on_screen("text-search-switches", cx));
    let asked = repo.queries().len();
    type_text(&repo.harness, "x", cx);
    pause(cx);
    assert_eq!(repo.queries().len(), asked);
    press(&repo.harness, "cmd-t", cx);
    pause(cx);
    assert!(!repo.harness.is_on_screen("text-search-switches", cx));
    assert_eq!(repo.queries().last().unwrap(), "retryx");
    let texts = repo.harness.takod.sent(method::FILE_SEARCH_TEXT);
    assert_eq!(texts.last().unwrap()["query"], "");
}

#[gpui::test]
fn it_asks_again_when_takod_is_back(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&["retry"], cx);
    repo.find_symbols("retry", cx);
    lose_takod(&repo.harness, cx);
    assert_eq!(message(&repo.harness, cx), "Waiting for takod…");
    repo.harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    pause(cx);
    assert_eq!(titles(&repo.harness, cx), ["retry"]);
}

#[gpui::test]
fn with_no_session_it_says_so(cx: &mut TestAppContext) {
    let takod: Arc<FakeTakod> = FakeTakod::new();
    let harness = Harness::start_with(cx, takod, true);
    press(&harness, "cmd-k", cx);
    press(&harness, "cmd-t", cx);
    pause(cx);
    assert_eq!(message(&harness, cx), "Open a session first");
    assert_eq!(harness.calls_to(FIND_SYMBOLS), 0);
}

#[gpui::test]
fn a_row_names_the_file_in_its_repo(cx: &mut TestAppContext) {
    let repo = Repo::with_symbols(&["retry"], cx);
    repo.find_symbols("retry", cx);
    let row = read_palette(&repo.harness, cx, |palette, _| {
        palette.selected_row().unwrap().clone()
    });
    assert_eq!(row.detail.map(PathBuf::from), Some(PathBuf::from("a.rs")));
    assert_eq!(row.badges, ["example.com/acme/api"]);
}
