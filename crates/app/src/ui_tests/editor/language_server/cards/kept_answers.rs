use super::*;
use crate::editor::language_server::form::ShowsAForm;

const YOUR_FILE: &str = "src/main.rs";

impl Repo {
    pub(super) fn picks_in_your_folder_and_cant_save(
        choices: Value,
        cx: &mut TestAppContext,
    ) -> Repo {
        let repo = Repo::asks(choices, cx);
        repo.click(YOUR_FOLDER, cx);
        repo.click(CODE_IN_YOUR_FOLDER, cx);
        repo.cant_save();
        repo.click("save-choice", cx);
        assert!(repo.sees(NOT_SAVED, cx));
        repo
    }

    fn ask_an_agent(&self, cx: &mut TestAppContext) {
        let takod = &self.harness.takod;
        let asked = json!({"session": "web", "shown": true, "removed": 0});
        takod.set_reply(method::ERROR_ASK, asked);
        self.click(ASK, cx);
    }

    pub(super) fn show_the_agents_session(&self, cx: &mut TestAppContext) {
        let takod = &self.harness.takod;
        let web = Path::new("/Users/example/repos/web");
        takod.set_reply(method::SESSION_GET, info("web", web, &web.join("arm")));
        let shown = json!({"about": {"session": "web"}});
        takod.ask_app(9, method::APP_SHOW, Some(shown));
        cx.run_until_parked();
        assert!(!self.sees(CHOICE, cx));
    }

    pub(super) fn come_back(&self, cx: &mut TestAppContext) {
        let info = info("api", &self.folder, &self.worktree);
        self.harness.takod.set_reply(method::SESSION_GET, info);
        self.click("session-api", cx);
        assert!(!self.sees(CHOICE, cx));
    }

    pub(super) fn ask_an_agent_and_come_back(&self, cx: &mut TestAppContext) {
        self.ask_an_agent(cx);
        self.show_the_agents_session(cx);
        self.come_back(cx);
    }

    fn open_the_card_and_save(&self, choices: Value, cx: &mut TestAppContext) -> Value {
        self.offers(choices);
        self.click(BUTTON, cx);
        assert!(self.sees(CHOICE, cx));
        assert!(!self.sees(NOT_SAVED, cx));
        let before = self.chosen().len();
        self.click("save-choice", cx);
        let sent = self.chosen();
        assert_eq!(sent.len(), before + 1);
        sent[before].clone()
    }
}

pub(super) fn answers(sent: &Value) -> [&str; 2] {
    ["run_in", "repo_code"].map(|key| sent[key].as_str().unwrap())
}

const FIRST: [&str; 2] = ["everywhere", "off"];
pub(super) const KEPT: [&str; 2] = ["your_folder", "your_folder"];

#[gpui::test]
fn your_answers_are_picked_again_until_a_save_works(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.ask_an_agent_and_come_back(cx);
    let sent = repo.open_the_card_and_save(first_choice(), cx);
    assert_eq!(answers(&sent), KEPT);
    repo.server_is(repo.rust_server("ask"), cx);
    let sent = repo.open_the_card_and_save(first_choice(), cx);
    assert_eq!(answers(&sent), FIRST);
}

#[gpui::test]
fn answers_you_change_while_the_agent_starts_are_kept(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.ask_an_agent(cx);
    repo.click(OFF, cx);
    repo.show_the_agents_session(cx);
    repo.come_back(cx);
    let sent = repo.open_the_card_and_save(first_choice(), cx);
    assert_eq!(answers(&sent), ["off", "off"]);
}

#[gpui::test]
fn your_answers_stay_when_you_look_and_leave_again(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.ask_an_agent_and_come_back(cx);
    repo.offers(first_choice());
    repo.click(BUTTON, cx);
    assert!(repo.sees(CHOICE, cx));
    repo.show_the_agents_session(cx);
    repo.come_back(cx);
    let sent = repo.open_the_card_and_save(first_choice(), cx);
    assert_eq!(answers(&sent), KEPT);
}

#[gpui::test]
fn a_save_that_works_after_the_card_closed_drops_your_answers(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.ask_an_agent(cx);
    repo.offers(first_choice());
    let editor = repo.editor(cx);
    let window = repo.harness.window(cx);
    let card_closed = window.update(cx, |workspace, window, cx| {
        editor.update(cx, |editor, cx| editor.send_the_choice(window, cx));
        workspace.select(Selection::Session(SessionId("web".to_string())), cx);
    });
    card_closed.unwrap();
    repo.show_the_agents_session(cx);
    repo.come_back(cx);
    repo.server_is(repo.rust_server("ask"), cx);
    let sent = repo.open_the_card_and_save(first_choice(), cx);
    assert_eq!(answers(&sent), FIRST);
}

#[gpui::test]
fn a_new_card_over_the_old_one_keeps_your_answers(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.ask_an_agent(cx);
    repo.offers(first_choice());
    let editor = repo.editor(cx);
    let window = repo.harness.window(cx);
    let pressed = window.update(cx, |_, window, cx| {
        editor.update(cx, |editor, cx| editor.press_status_button(window, cx))
    });
    pressed.unwrap();
    cx.run_until_parked();
    assert!(!repo.sees(NOT_SAVED, cx));
    repo.click("save-choice", cx);
    assert_eq!(answers(&repo.chosen().pop().unwrap()), KEPT);
}

#[gpui::test]
fn cancel_and_esc_drop_your_answers(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.offers(first_choice());
    repo.ask_an_agent_and_come_back(cx);
    repo.click(BUTTON, cx);
    repo.click("cancel-choice", cx);
    repo.click(BUTTON, cx);
    repo.click(YOUR_FOLDER, cx);
    repo.cant_save();
    repo.click("save-choice", cx);
    repo.offers(first_choice());
    repo.ask_an_agent_and_come_back(cx);
    repo.click(BUTTON, cx);
    repo.press("escape", cx);
    let sent = repo.open_the_card_and_save(first_choice(), cx);
    assert_eq!(answers(&sent), FIRST);
}

#[gpui::test]
fn without_ask_an_agent_no_answers_are_kept(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.show_the_agents_session(cx);
    repo.come_back(cx);
    let sent = repo.open_the_card_and_save(first_choice(), cx);
    assert_eq!(answers(&sent), FIRST);
}

#[gpui::test]
fn your_answers_are_for_the_repo_and_not_only_the_file(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.ask_an_agent_and_come_back(cx);
    let yours = repo.folder.join(YOUR_FILE);
    fs::create_dir_all(yours.parent().unwrap()).unwrap();
    fs::write(&yours, RETRY_TEXT).unwrap();
    let in_your_folder = server(&repo.folder, "rust", "ask");
    let takod = &repo.harness.takod;
    takod.set_reply(method::LANGUAGE_SERVER_OPEN, in_your_folder);
    repo.open_path(yours.clone(), cx);
    let sent = repo.open_the_card_and_save(first_choice(), cx);
    assert_eq!(sent["path"], json!(yours));
    assert_eq!(answers(&sent), KEPT);
}

#[gpui::test]
fn another_language_gets_its_own_answers(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.ask_an_agent_and_come_back(cx);
    let typescript = server(&repo.worktree, "typescript", "ask");
    let takod = &repo.harness.takod;
    takod.set_reply(method::LANGUAGE_SERVER_OPEN, typescript);
    repo.open_path(repo.file(NET), cx);
    let for_typescript = changed(first_choice(), "language", "typescript");
    let sent = repo.open_the_card_and_save(for_typescript, cx);
    assert_eq!(answers(&sent), FIRST);
}

#[gpui::test]
fn a_program_file_that_changed_shows_before_your_answers_accept_it(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.ask_an_agent_and_come_back(cx);
    let sent_before = repo.chosen().len();
    let new = choices(Value::Null, Value::Null, &[changed_toolchain()]);
    repo.offers(changed(new, "digest", "two"));
    repo.click(BUTTON, cx);
    assert!(repo.sees("program-file-rust-toolchain.toml", cx));
    assert_eq!(repo.chosen().len(), sent_before);
    repo.click("save-choice", cx);
    let sent = repo.chosen().pop().unwrap();
    assert_eq!(sent["digest"], "two");
    assert_eq!(answers(&sent), KEPT);
}

pub(super) fn saved(files: &[Value]) -> Value {
    choices(json!("your_folder"), json!("off"), files)
}

const SAVED: [&str; 2] = ["your_folder", "off"];

impl Repo {
    pub(super) fn reviews_with_kept_answers(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::picks_in_your_folder_and_cant_save(saved(&[]), cx);
        repo.ask_an_agent_and_come_back(cx);
        repo.server_is(repo.rust_server("changed"), cx);
        repo.offers(saved(&[changed_toolchain()]));
        repo.click(BUTTON, cx);
        assert!(repo.sees(REVIEW, cx));
        repo
    }

    pub(super) fn change_and_save(&self, cx: &mut TestAppContext) -> Value {
        let off = changed(self.rust_server("off"), "reason", "your_choice");
        self.server_is(off, cx);
        self.open_the_card_and_save(saved(&[]), cx)
    }
}

#[gpui::test]
fn accept_and_start_never_sends_answers_the_review_doesnt_show(cx: &mut TestAppContext) {
    let repo = Repo::reviews_with_kept_answers(cx);
    repo.click("accept-and-start", cx);
    let sent = repo.chosen().pop().unwrap();
    assert_eq!(answers(&sent), SAVED);
    assert_eq!(answers(&repo.change_and_save(cx)), SAVED);
}

#[gpui::test]
fn not_now_keeps_your_answers_for_the_choice(cx: &mut TestAppContext) {
    let repo = Repo::reviews_with_kept_answers(cx);
    repo.click("not-now", cx);
    assert_eq!(answers(&repo.change_and_save(cx)), KEPT);
}

#[gpui::test]
fn cancel_drops_your_answers_when_a_review_turned_into_the_choice(cx: &mut TestAppContext) {
    let repo = Repo::reviews_with_kept_answers(cx);
    let config = program_file(".cargo/config.toml", lines(&[("added", "[build]")]));
    repo.offers(saved(&[changed_toolchain(), config]));
    repo.harness.takod.fail_with(
        method::LANGUAGE_SERVER_CHOOSE,
        RpcError::new(code::TRUST_CHANGED, "the program files changed"),
    );
    repo.click("accept-and-start", cx);
    assert!(repo.sees(CHOICE, cx));
    repo.click("cancel-choice", cx);
    assert_eq!(answers(&repo.change_and_save(cx)), SAVED);
}
