use super::*;
use crate::ui_tests::editor::menu::right_click_in_the_text;

const TYPE_DEFINITION: &str = "editor-go-to-type-definition";
const IMPLEMENTATIONS: &str = "editor-go-to-implementations";
const DECLARATION: &str = "editor-go-to-declaration";

fn pick(repo: &Repo, row: &'static str, cx: &mut TestAppContext) {
    right_click_in_the_text(repo, cx);
    repo.click(row, cx);
}

#[gpui::test]
fn each_row_asks_for_its_kind(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    let rows = [
        (
            "editor-go-to-definition",
            &["definition", "uses"][..],
            "No definition found",
        ),
        (DECLARATION, &["declaration"], "No declaration found"),
        (
            TYPE_DEFINITION,
            &["type_definition"],
            "No type definition found",
        ),
        (
            IMPLEMENTATIONS,
            &["implementation"],
            "No implementations found",
        ),
    ];
    for (row, kinds, found_none) in rows {
        let before = repo.sent(method::LANGUAGE_SERVER_PLACES).len();
        pick(&repo, row, cx);
        let asked = &repo.sent(method::LANGUAGE_SERVER_PLACES)[before..];
        let asked: Vec<_> = asked.iter().map(|asked| asked["kind"].clone()).collect();
        assert_eq!(asked, kinds, "{row}");
        assert_eq!(repo.status(cx).as_deref(), Some(found_none));
    }
}

#[gpui::test]
fn find_uses_works_from_the_menu(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.finds(PlaceKind::Uses, &[(NET, 0, 9), (NET, 2, 6)]);
    pick(&repo, "editor-find-uses", cx);
    assert!(repo.sees("place-list", cx));
}

#[gpui::test]
fn only_a_rust_file_has_a_declaration(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    right_click_in_the_text(&repo, cx);
    assert!(repo.sees(TYPE_DEFINITION, cx));
    assert!(!repo.sees(DECLARATION, cx));
}

#[gpui::test]
fn the_symbols_open_from_the_menu_with_no_server(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "ask", cx);
    pick(&repo, "editor-symbols", cx);
    assert!(repo.sees("symbol-tree", cx));
}

#[gpui::test]
fn the_rows_do_nothing_when_no_server_runs(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "ask", cx);
    pick(&repo, IMPLEMENTATIONS, cx);
    assert!(repo.sees("editor-menu", cx));
    assert_eq!(
        repo.sent(method::LANGUAGE_SERVER_PLACES),
        Vec::<Value>::new()
    );
}
