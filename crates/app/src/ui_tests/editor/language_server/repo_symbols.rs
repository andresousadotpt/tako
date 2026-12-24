use tako_protocol::language_server::{LanguageServerFoundSymbols, SearchedServer, ServerState};

use super::*;
use crate::ui_tests::editor::menu::right_click_in_the_text;

const REPO_ROW: &str = "editor-repo-symbols";
const TEXT_ROW: &str = "editor-text-search";
const PALETTE: &str = "command-palette";

impl Repo {
    fn shows_only_symbols(&self, cx: &mut TestAppContext) -> bool {
        let before = "Type the name of a function, a type, or a constant.";
        self.sees("palette-message", cx) && self.palette_message(cx).as_deref() == Some(before)
    }
}

fn server_in_the_repo(repo: &Repo, state: ServerState) {
    let server: LanguageServer = serde_json::from_value(repo.rust_server("running")).unwrap();
    let searched = SearchedServer {
        server: LanguageServer { state, ..server },
        folder: repo.worktree.clone(),
        repo: None,
        no_answer: false,
    };
    let takod = &repo.harness.takod;
    takod.set_found_symbols(LanguageServerFoundSymbols {
        symbols: Vec::new(),
        servers: vec![searched],
    });
}

#[gpui::test]
fn cmd_t_in_the_editor_opens_only_the_symbols(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    server_in_the_repo(&repo, ServerState::Running);
    repo.press("cmd-t", cx);
    assert!(repo.shows_only_symbols(cx));
    repo.press("escape", cx);
    assert!(!repo.sees(PALETTE, cx));
}

#[gpui::test]
fn cmd_t_works_from_the_symbols_in_the_file(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    server_in_the_repo(&repo, ServerState::Running);
    repo.press("shift-cmd-o", cx);
    assert!(repo.sees("symbol-tree", cx));
    repo.press("cmd-t", cx);
    assert!(repo.shows_only_symbols(cx));
}

#[gpui::test]
fn cmd_t_outside_the_editor_opens_no_symbols(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.click("composer-input", cx);
    repo.press("cmd-t", cx);
    assert!(!repo.sees(PALETTE, cx));
    assert_eq!(
        repo.sent(method::LANGUAGE_SERVER_FIND_SYMBOLS),
        [] as [Value; 0]
    );
}

#[gpui::test]
fn the_menu_opens_the_symbols_only_with_a_server(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "ask", cx);
    server_in_the_repo(&repo, ServerState::Running);
    right_click_in_the_text(&repo, cx);
    repo.click(REPO_ROW, cx);
    assert!(!repo.sees(PALETTE, cx));
    repo.press("escape", cx);
    repo.server_is(repo.rust_server("running"), cx);
    right_click_in_the_text(&repo, cx);
    repo.click(REPO_ROW, cx);
    assert!(repo.shows_only_symbols(cx));
}

#[gpui::test]
fn the_menu_opens_text_search_without_a_server(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "ask", cx);
    right_click_in_the_text(&repo, cx);
    repo.click(TEXT_ROW, cx);
    assert!(repo.sees("text-search-switches", cx));
}

#[gpui::test]
fn the_palette_action_switches_to_the_symbols(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    server_in_the_repo(&repo, ServerState::Running);
    repo.type_in_the_palette("symbols in the repo", cx);
    repo.press("enter", cx);
    assert!(repo.shows_only_symbols(cx));
}

#[gpui::test]
fn the_palette_action_waits_with_no_server(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "ask", cx);
    let why = repo.why_it_waits("Symbols in the repo", cx);
    assert_eq!(why.as_deref(), Some("No language server is running"));
}
