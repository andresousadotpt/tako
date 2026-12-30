use super::*;
use crate::ui_tests::editor::menu::right_click_in_the_text;

const CHOICE: &str = "language-server-choice";

pub(super) fn first_choice() -> Value {
    json!({
        "language": "rust",
        "has_repo": false,
        "run_in": null,
        "repo_code": null,
        "digest": "one",
        "program_files": [],
    })
}

impl Repo {
    fn in_a_plain_folder(state: &str, cx: &mut TestAppContext) -> Repo {
        Repo::in_a_folder(state, |_, _| {}, cx)
    }

    pub(super) fn in_a_folder(
        state: &str,
        change: impl FnOnce(&Repo, &mut Value),
        cx: &mut TestAppContext,
    ) -> Repo {
        let repo = Repo::open(&[], cx);
        let takod = &repo.harness.takod;
        let mut plain = info("api", &repo.folder, &repo.worktree);
        plain["repos"] = json!([{"repo": "folder/9f2c", "folder": repo.folder}]);
        plain["arms"] = json!([]);
        change(&repo, &mut plain);
        takod.set_reply(method::SESSION_GET, plain.clone());
        takod.notify_app(method::SESSION_CHANGED, Some(plain));
        let file = repo.folder.join(RETRY);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, RETRY_TEXT).unwrap();
        takod.set_reply(
            method::LANGUAGE_SERVER_OPEN,
            server(&repo.folder, "rust", state),
        );
        let starting = server(&repo.folder, "rust", "starting");
        takod.set_reply(method::LANGUAGE_SERVER_CHOOSE, starting);
        takod.set_reply(method::LANGUAGE_SERVER_CHOICES, first_choice());
        cx.run_until_parked();
        repo.open_path(repo.folder.join(RETRY), cx);
        repo
    }

    pub(super) fn chosen_answers(&self) -> Vec<[Value; 2]> {
        let sent = self.sent(method::LANGUAGE_SERVER_CHOOSE);
        let answers = |sent: &Value| ["run_in", "repo_code"].map(|key| sent[key].clone());
        sent.iter().map(answers).collect()
    }

    fn searches_in_the_menu(&self, cx: &mut TestAppContext) -> Vec<&'static str> {
        right_click_in_the_text(self, cx);
        let editor = self.editor(cx);
        let searches = cx.read_entity(&editor, |editor, _| editor.searches_in_the_menu());
        self.press("escape", cx);
        searches
    }

    fn symbol_searches_in_the_palette(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.type_in_the_palette("symbols in the", cx);
        let mut titles = self.titles_in_the_palette(cx);
        titles.retain(|title| title.starts_with("Symbols in the "));
        titles.sort();
        self.press("cmd-k", cx);
        titles
    }
}

#[gpui::test]
fn a_plain_folder_has_two_answers_and_starts_here_with_never(cx: &mut TestAppContext) {
    let repo = Repo::in_a_plain_folder("ask", cx);
    let asks = "rust-analyzer is off until you choose";
    assert_eq!(repo.status(cx).as_deref(), Some(asks));
    repo.click(BUTTON, cx);
    assert!(repo.sees(CHOICE, cx));
    for answer in ["where-it-runs-1", "repo-code-1"] {
        assert!(repo.sees(answer, cx), "{answer}");
    }
    for answer in ["where-it-runs-2", "repo-code-2"] {
        assert!(!repo.sees(answer, cx), "{answer}");
    }
    repo.click("save-choice", cx);
    assert_eq!(repo.chosen_answers(), [["your_folder", "off"]]);
    assert_eq!(
        repo.status(cx).as_deref(),
        Some("rust-analyzer is reading the folder…")
    );
}

#[gpui::test]
fn the_card_names_a_plain_folder(cx: &mut TestAppContext) {
    let repo = Repo::in_a_plain_folder("ask", cx);
    repo.click(BUTTON, cx);
    let title = "When may rust-analyzer run in api?";
    assert_eq!(repo.card_title(cx).as_deref(), Some(title));
}

#[gpui::test]
fn off_in_a_plain_folder_takes_the_folders_code_with_it(cx: &mut TestAppContext) {
    let repo = Repo::in_a_plain_folder("ask", cx);
    repo.click(BUTTON, cx);
    repo.click("repo-code-1", cx);
    repo.click("save-choice", cx);
    repo.server_is(server(&repo.folder, "rust", "ask"), cx);
    repo.click(BUTTON, cx);
    repo.click("repo-code-1", cx);
    repo.click("where-it-runs-0", cx);
    repo.click("save-choice", cx);
    let expected = [["your_folder", "your_folder"], ["off", "off"]];
    assert_eq!(repo.chosen_answers(), expected);
}

#[gpui::test]
fn answers_for_a_plain_folder_are_kept_until_a_save_works(cx: &mut TestAppContext) {
    let repo = Repo::in_a_plain_folder("ask", cx);
    repo.click(BUTTON, cx);
    repo.click("repo-code-1", cx);
    let full = RpcError::internal("No space left on device");
    let takod = &repo.harness.takod;
    takod.fail_with(method::LANGUAGE_SERVER_CHOOSE, full);
    repo.click("save-choice", cx);
    let asked = json!({"session": "web", "shown": true, "removed": 0});
    takod.set_reply(method::ERROR_ASK, asked);
    repo.click("ask-about-failed-save", cx);
    repo.click("session-web", cx);
    repo.click("session-api", cx);
    repo.open_path(repo.folder.join(RETRY), cx);
    assert!(!repo.sees(CHOICE, cx));
    let starting = server(&repo.folder, "rust", "starting");
    takod.set_reply(method::LANGUAGE_SERVER_CHOOSE, starting);
    repo.click(BUTTON, cx);
    repo.click("save-choice", cx);
    let kept = ["your_folder", "your_folder"];
    assert_eq!(repo.chosen_answers(), [kept, kept]);
}

#[gpui::test]
fn in_a_repo_the_symbols_are_in_the_repo(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    let in_the_menu = ["Symbols in the file", "Symbols in the repo", "Text search"];
    assert_eq!(repo.searches_in_the_menu(cx), in_the_menu);
    let in_the_palette = ["Symbols in the file", "Symbols in the repo"];
    assert_eq!(repo.symbol_searches_in_the_palette(cx), in_the_palette);
}

#[gpui::test]
fn in_a_plain_folder_the_symbols_are_in_the_folder(cx: &mut TestAppContext) {
    let repo = Repo::in_a_plain_folder("running", cx);
    let in_the_menu = [
        "Symbols in the file",
        "Symbols in the folder",
        "Text search",
    ];
    assert_eq!(repo.searches_in_the_menu(cx), in_the_menu);
    let in_the_palette = ["Symbols in the file", "Symbols in the folder"];
    assert_eq!(repo.symbol_searches_in_the_palette(cx), in_the_palette);
    repo.type_in_the_palette("symbols in the folder", cx);
    repo.press("enter", cx);
    assert_eq!(repo.sent(method::LANGUAGE_SERVER_FIND_SYMBOLS).len(), 1);
}
