use tako_protocol::language_server::{FileSymbol, SymbolKind, TextSpan};

use super::*;

const SYMBOLS: &str = method::LANGUAGE_SERVER_SYMBOLS;
const TREE: &str = "symbol-tree";
const ROW: &str = "symbols-row";
const QUEUE_TEXT: &str = "export class SyncQueue {\n  items = []\n\n  flush() {\n    const batch = 1\n  }\n}\n\nconst wait = 1\n";
const WHOLE_TREE: [&str; 4] = [
    "  SyncQueue class",
    "    items property",
    "    flush method",
    "  wait variable",
];

fn symbol(
    name: &str,
    kind: SymbolKind,
    lines: (u32, u32),
    at: (u32, u32),
    children: Vec<FileSymbol>,
) -> FileSymbol {
    let place = |line, column| TextPlace { line, column };
    FileSymbol {
        name: name.to_string(),
        kind,
        span: TextSpan {
            start: place(lines.0, 0),
            end: place(lines.1, 90),
        },
        at: place(at.0, at.1),
        children,
    }
}

fn queue_symbols() -> Vec<FileSymbol> {
    let items = symbol("items", SymbolKind::Property, (1, 1), (1, 2), Vec::new());
    let flush = symbol("flush", SymbolKind::Method, (3, 5), (3, 2), Vec::new());
    vec![
        symbol(
            "SyncQueue",
            SymbolKind::Class,
            (0, 6),
            (0, 13),
            vec![items, flush],
        ),
        symbol("wait", SymbolKind::Variable, (8, 8), (8, 6), Vec::new()),
    ]
}

fn queue(state: &str, cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_a_server("typescript", state, cx);
    repo.harness.takod.set_symbols(queue_symbols());
    fs::write(repo.file("lib/queue.ts"), QUEUE_TEXT).unwrap();
    repo.open_path(repo.file("lib/queue.ts"), cx);
    repo
}

impl Repo {
    fn names(&self, cx: &mut TestAppContext) -> Vec<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.names_around_the_caret())
    }

    fn tree(&self, cx: &mut TestAppContext) -> Option<Vec<String>> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| editor.tree_text(cx))
    }

    fn asked_about_the_queue(&self) -> Vec<Value> {
        let queue = json!(self.file("lib/queue.ts"));
        let asked = self.sent(SYMBOLS).into_iter();
        asked.filter(|asked| asked["path"] == queue).collect()
    }

    fn rest(&self, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn the_row_shows_the_names_around_your_caret(cx: &mut TestAppContext) {
    let repo = queue("running", cx);
    assert!(repo.sees(ROW, cx));
    assert_eq!(repo.names(cx), ["SyncQueue"]);
    repo.press("down down down down", cx);
    assert_eq!(repo.names(cx), ["SyncQueue", "flush"]);
    repo.press("down down down", cx);
    assert_eq!(repo.names(cx), Vec::<String>::new());
    assert!(!repo.sees("names-around-the-caret", cx));
    assert_eq!(repo.asked_about_the_queue().len(), 1);
}

#[gpui::test]
fn the_tree_opens_at_the_name_around_your_caret(cx: &mut TestAppContext) {
    let repo = queue("running", cx);
    repo.press("down down down down shift-cmd-o", cx);
    let mut expected = WHOLE_TREE;
    expected[2] = ">   flush method";
    assert_eq!(repo.tree(cx).unwrap(), expected);
    repo.press("up up enter", cx);
    assert_eq!(repo.tree(cx), None);
    assert_eq!(repo.caret(cx), (0, 13));
    repo.type_text("My", cx);
    assert!(repo.text(cx).unwrap().contains("class MySyncQueue"));
}

#[gpui::test]
fn a_filter_keeps_the_matches_and_picks_the_first(cx: &mut TestAppContext) {
    let repo = queue("running", cx);
    repo.press("shift-cmd-o", cx);
    repo.type_text("ITEM", cx);
    let shown = ["  SyncQueue class", ">   items property"];
    assert_eq!(repo.tree(cx).unwrap(), shown);
    repo.type_text("x", cx);
    assert_eq!(repo.tree(cx).unwrap(), Vec::<String>::new());
    assert!(repo.sees("tree-message", cx));
    assert!(repo.sees("tree-message-detail", cx));
    repo.press("enter", cx);
    assert!(repo.sees(TREE, cx));
    repo.press("backspace enter", cx);
    assert_eq!(repo.caret(cx), (1, 2));
}

#[gpui::test]
fn the_tree_closes_with_esc_a_click_beside_it_and_the_row(cx: &mut TestAppContext) {
    let repo = queue("running", cx);
    repo.press("shift-cmd-o", cx);
    assert!(repo.sees(TREE, cx));
    repo.press("escape", cx);
    assert!(!repo.sees(TREE, cx));
    repo.click(ROW, cx);
    assert!(repo.sees(TREE, cx));
    repo.click(ROW, cx);
    assert!(!repo.sees(TREE, cx));
    repo.press("shift-cmd-o", cx);
    repo.click("editor-status", cx);
    assert!(!repo.sees(TREE, cx));
    repo.type_text("x", cx);
    assert!(repo.text(cx).unwrap().starts_with("xexport"));
}

#[gpui::test]
fn a_click_on_the_arrow_closes_a_level_and_a_click_on_a_name_goes_there(cx: &mut TestAppContext) {
    let repo = queue("running", cx);
    repo.press("shift-cmd-o", cx);
    repo.click("symbol-chevron-0", cx);
    let shown = ["> SyncQueue class", "  wait variable"];
    assert_eq!(repo.tree(cx).unwrap(), shown);
    repo.click("symbol-chevron-0", cx);
    assert_eq!(repo.tree(cx).unwrap().len(), WHOLE_TREE.len());
    repo.click("symbol-row-3", cx);
    assert_eq!(repo.caret(cx), (8, 6));
}

#[gpui::test]
fn the_names_come_again_when_you_stop_typing(cx: &mut TestAppContext) {
    let repo = queue("running", cx);
    repo.type_text("\n", cx);
    repo.type_text("\n", cx);
    assert_eq!(repo.names(cx), ["SyncQueue"]);
    assert_eq!(repo.asked_about_the_queue().len(), 1);
    repo.rest(cx);
    assert_eq!(repo.names(cx), ["SyncQueue"]);
    let asked = repo.asked_about_the_queue();
    assert_eq!(asked.len(), 2);
    let edits = repo.sent(method::LANGUAGE_SERVER_EDIT);
    assert_eq!(asked[1]["version"], edits.last().unwrap()["version"]);
    repo.rest(cx);
    assert_eq!(repo.asked_about_the_queue().len(), 2);
}

#[gpui::test]
fn with_no_server_the_list_is_flat(cx: &mut TestAppContext) {
    let repo = queue("ask", cx);
    repo.press("down down down down shift-cmd-o", cx);
    let shown = ["  SyncQueue class", "> flush method", "  wait variable"];
    assert_eq!(repo.names(cx), ["flush"]);
    assert_eq!(repo.tree(cx).unwrap(), shown);
    assert_eq!(repo.asked_about_the_queue().len(), 0);
}

#[gpui::test]
fn the_tree_takes_the_place_of_the_flat_list_when_the_server_is_ready(cx: &mut TestAppContext) {
    let repo = queue("starting", cx);
    repo.press("shift-cmd-o", cx);
    let footer = "The tree shows when TypeScript has read the repo.";
    assert_eq!(repo.tree(cx).unwrap().last().unwrap(), footer);
    assert!(repo.sees("tree-footer", cx));
    assert_eq!(repo.asked_about_the_queue().len(), 0);
    repo.server_is(server(&repo.worktree, "typescript", "running"), cx);
    let mut expected = WHOLE_TREE;
    expected[0] = "> SyncQueue class";
    assert_eq!(repo.tree(cx).unwrap(), expected);
    assert!(!repo.sees("tree-footer", cx));
}

#[gpui::test]
fn a_server_that_stops_keeps_the_tree_and_isnt_started_again(cx: &mut TestAppContext) {
    let repo = queue("running", cx);
    repo.server_is(server(&repo.worktree, "typescript", "stopped"), cx);
    repo.rest(cx);
    assert_eq!(repo.asked_about_the_queue().len(), 1);
    assert_eq!(repo.names(cx), ["SyncQueue"]);
}

#[gpui::test]
fn a_server_that_cant_answer_gives_the_flat_list(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let error = RpcError::internal("no answer");
    repo.harness.takod.fail_with(SYMBOLS, error);
    fs::write(repo.file("lib/queue.ts"), QUEUE_TEXT).unwrap();
    repo.open_path(repo.file("lib/queue.ts"), cx);
    repo.press("shift-cmd-o", cx);
    assert_eq!(repo.tree(cx).unwrap().len(), 3);
}

#[gpui::test]
fn the_tree_comes_when_a_server_that_crashed_is_back(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let error = RpcError::internal("no answer");
    repo.harness.takod.fail_with(SYMBOLS, error);
    fs::write(repo.file("lib/queue.ts"), QUEUE_TEXT).unwrap();
    repo.open_path(repo.file("lib/queue.ts"), cx);
    repo.press("shift-cmd-o", cx);
    assert_eq!(repo.tree(cx).unwrap().len(), 3);
    repo.harness.takod.answer_again(SYMBOLS);
    repo.harness.takod.set_symbols(queue_symbols());
    for state in ["starting", "running"] {
        repo.server_is(server(&repo.worktree, "typescript", state), cx);
    }
    assert_eq!(repo.tree(cx).unwrap().len(), WHOLE_TREE.len());
}

#[gpui::test]
fn an_answer_for_another_version_isnt_shown(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let old = json!({"version": 99, "symbols": queue_symbols()});
    repo.harness.takod.set_reply(SYMBOLS, old);
    fs::write(repo.file("lib/queue.ts"), "const only = 1\n").unwrap();
    repo.open_path(repo.file("lib/queue.ts"), cx);
    repo.press("shift-cmd-o", cx);
    assert_eq!(repo.tree(cx).unwrap(), ["> only variable"]);
}

#[gpui::test]
fn a_file_with_no_symbols_says_so(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.press("shift-cmd-o", cx);
    assert_eq!(repo.tree(cx).unwrap(), Vec::<String>::new());
    assert!(repo.sees("tree-message", cx));
    repo.press("enter", cx);
    assert!(repo.sees(TREE, cx));
}

#[gpui::test]
fn another_kind_of_file_has_no_row_and_no_tree(cx: &mut TestAppContext) {
    let repo = queue("running", cx);
    repo.press("shift-cmd-o", cx);
    fs::write(repo.file("README.md"), "# api\n").unwrap();
    repo.open_path(repo.file("README.md"), cx);
    assert!(!repo.sees(TREE, cx));
    assert!(!repo.sees(ROW, cx));
    repo.press("shift-cmd-o", cx);
    assert!(!repo.sees(TREE, cx));
}
