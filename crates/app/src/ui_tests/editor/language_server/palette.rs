use super::*;
use crate::palette::instead::Instead;
use crate::palette::rows::Row;

impl Repo {
    pub(super) fn type_in_the_palette(&self, text: &str, cx: &mut TestAppContext) {
        self.press("cmd-k", cx);
        let palette = self.palette(cx);
        let window = self.harness.window(cx);
        window
            .update(cx, |_, window, cx| {
                palette.update(cx, |palette, cx| palette.type_text(text, window, cx))
            })
            .unwrap();
        cx.run_until_parked();
    }

    fn palette(&self, cx: &mut TestAppContext) -> gpui::Entity<crate::palette::view::PaletteView> {
        let window = self.harness.window(cx);
        window
            .read_with(cx, |workspace, _| workspace.palette().unwrap().clone())
            .unwrap()
    }

    pub(super) fn palette_message(&self, cx: &mut TestAppContext) -> Option<String> {
        let palette = self.palette(cx);
        cx.read_entity(&palette, |palette, _| match palette.instead_of_rows() {
            Some(Instead::Message(message)) => Some(message.title.clone()),
            _ => None,
        })
    }

    fn row(&self, title: &str, cx: &mut TestAppContext) -> Option<Row> {
        let palette = self.palette(cx);
        cx.read_entity(&palette, |palette, _| {
            let mut rows = palette.groups().iter().flat_map(|group| &group.rows);
            rows.find(|row| row.title == title).cloned()
        })
    }

    pub(super) fn titles_in_the_palette(&self, cx: &mut TestAppContext) -> Vec<String> {
        let palette = self.palette(cx);
        cx.read_entity(&palette, |palette, _| {
            let rows = palette.groups().iter().flat_map(|group| &group.rows);
            rows.map(|row| row.title.clone()).collect()
        })
    }

    pub(super) fn why_it_waits(&self, title: &str, cx: &mut TestAppContext) -> Option<String> {
        self.type_in_the_palette(title, cx);
        let row = self.row(title, cx).unwrap();
        self.press("cmd-k", cx);
        row.waits.then_some(row.detail).flatten()
    }
}

#[gpui::test]
fn find_uses_runs_from_the_palette_and_opens_the_list(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.finds(PlaceKind::Uses, &[(NET, 0, 9), (NET, 2, 6)]);
    repo.type_in_the_palette("find uses", cx);
    repo.press("enter", cx);
    assert!(repo.sees("place-list", cx));
}

#[gpui::test]
fn each_action_asks_for_its_kind(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    let actions = [
        ("Go to definition", "definition"),
        ("Go to declaration", "declaration"),
        ("Go to type definition", "type_definition"),
        ("Go to implementations", "implementation"),
    ];
    for (name, kind) in actions {
        let before = repo.sent(method::LANGUAGE_SERVER_PLACES).len();
        repo.type_in_the_palette(name, cx);
        repo.press("enter", cx);
        let asked = &repo.sent(method::LANGUAGE_SERVER_PLACES)[before..];
        assert_eq!(asked[0]["kind"], kind, "{name}");
        repo.press("escape", cx);
    }
}

#[gpui::test]
fn an_action_on_code_says_why_it_cant_run(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "ask", cx);
    let why = repo.why_it_waits("Find uses", cx);
    assert_eq!(why.as_deref(), Some("No language server is running"));
    let why = repo.why_it_waits("Go to declaration", cx);
    assert_eq!(why.as_deref(), Some("Only in a Rust file"));
    let why = repo.why_it_waits("Fold", cx);
    assert_eq!(why.as_deref(), Some("Nothing to fold here"));
    let why = repo.why_it_waits("Unfold", cx);
    assert_eq!(why.as_deref(), Some("Nothing to unfold here"));
}

#[gpui::test]
fn the_actions_that_need_no_server_run_from_the_palette(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "ask", cx);
    repo.press("down down down", cx);
    repo.type_in_the_palette("symbols in the file", cx);
    repo.press("enter", cx);
    assert!(repo.sees("symbol-tree", cx));
    repo.press("escape", cx);
    for (name, can_unfold) in [("Fold", true), ("Unfold", false)] {
        repo.type_in_the_palette(name, cx);
        repo.press("enter", cx);
        let editor = repo.editor(cx);
        let shown = cx.read_entity(&editor, |editor, cx| editor.can_unfold(cx));
        assert_eq!(shown, can_unfold, "{name}");
    }
}
