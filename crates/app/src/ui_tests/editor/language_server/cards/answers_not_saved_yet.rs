use super::kept_answers::saved;
use super::*;

const NOT_SAVED_YET: &str = "answers-not-saved-yet";

impl Repo {
    fn opens_the_card_again(&self, choices: Value, cx: &mut TestAppContext) {
        self.offers(choices);
        self.click(BUTTON, cx);
        assert!(self.sees(CHOICE, cx));
        assert!(!self.sees(NOT_SAVED, cx));
    }

    fn opens_with_kept_answers(choices: Value, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::picks_in_your_folder_and_cant_save(choices.clone(), cx);
        repo.ask_an_agent_and_come_back(cx);
        repo.opens_the_card_again(choices, cx);
        assert!(repo.sees(NOT_SAVED_YET, cx));
        repo
    }
}

#[gpui::test]
fn the_line_shows_until_a_save_works(cx: &mut TestAppContext) {
    let repo = Repo::opens_with_kept_answers(first_choice(), cx);
    repo.click(OFF, cx);
    assert!(repo.sees(NOT_SAVED_YET, cx));
    repo.cant_save();
    repo.click("save-choice", cx);
    assert!(repo.sees(NOT_SAVED, cx));
    assert!(!repo.sees(NOT_SAVED_YET, cx));
    repo.offers(first_choice());
    repo.click("save-choice", cx);
    assert!(!repo.sees(CHOICE, cx));
    repo.server_is(repo.rust_server("ask"), cx);
    repo.opens_the_card_again(saved(&[]), cx);
    assert!(!repo.sees(NOT_SAVED_YET, cx));
}

#[gpui::test]
fn answers_an_agent_saved_for_you_have_no_line(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    repo.ask_an_agent_and_come_back(cx);
    let same = choices(json!("your_folder"), json!("your_folder"), &[]);
    repo.opens_the_card_again(same, cx);
    assert!(!repo.sees(NOT_SAVED_YET, cx));
    repo.click(OFF, cx);
    assert!(repo.sees(NOT_SAVED_YET, cx));
}

#[gpui::test]
fn cancel_ends_the_line(cx: &mut TestAppContext) {
    let repo = Repo::opens_with_kept_answers(first_choice(), cx);
    repo.click("cancel-choice", cx);
    repo.opens_the_card_again(first_choice(), cx);
    assert!(!repo.sees(NOT_SAVED_YET, cx));
}

#[gpui::test]
fn esc_ends_the_line(cx: &mut TestAppContext) {
    let repo = Repo::opens_with_kept_answers(saved(&[]), cx);
    repo.press("escape", cx);
    repo.opens_the_card_again(saved(&[]), cx);
    assert!(!repo.sees(NOT_SAVED_YET, cx));
}

#[gpui::test]
fn without_kept_answers_the_line_never_shows(cx: &mut TestAppContext) {
    let repo = Repo::picks_in_your_folder_and_cant_save(first_choice(), cx);
    assert!(!repo.sees(NOT_SAVED_YET, cx));
    repo.show_the_agents_session(cx);
    repo.come_back(cx);
    repo.opens_the_card_again(first_choice(), cx);
    assert!(!repo.sees(NOT_SAVED_YET, cx));
}

#[gpui::test]
fn a_review_that_turns_into_the_choice_has_no_line(cx: &mut TestAppContext) {
    let repo = Repo::reviews_with_kept_answers(cx);
    assert!(!repo.sees(NOT_SAVED_YET, cx));
    let config = program_file(".cargo/config.toml", lines(&[("added", "[build]")]));
    repo.offers(saved(&[changed_toolchain(), config]));
    repo.harness.takod.fail_with(
        method::LANGUAGE_SERVER_CHOOSE,
        RpcError::new(code::TRUST_CHANGED, "the program files changed"),
    );
    repo.click("accept-and-start", cx);
    assert!(repo.sees(CHOICE, cx));
    assert!(!repo.sees(NOT_SAVED_YET, cx));
}

#[gpui::test]
fn each_language_has_its_own_line(cx: &mut TestAppContext) {
    let for_typescript = changed(first_choice(), "language", "typescript");
    let repo = Repo::with_a_server("typescript", "ask", cx);
    repo.opens_the_card_again(for_typescript.clone(), cx);
    repo.cant_save();
    repo.click("save-choice", cx);
    repo.ask_an_agent_and_come_back(cx);
    repo.opens_the_card_again(for_typescript, cx);
    assert!(repo.sees(NOT_SAVED_YET, cx));
    let takod = &repo.harness.takod;
    takod.set_reply(method::LANGUAGE_SERVER_OPEN, repo.rust_server("ask"));
    repo.open_path(repo.file(RETRY), cx);
    repo.opens_the_card_again(first_choice(), cx);
    assert!(!repo.sees(NOT_SAVED_YET, cx));
}
