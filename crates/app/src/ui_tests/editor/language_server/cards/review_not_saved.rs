use super::kept_answers::{KEPT, answers};
use super::*;

const ACCEPT: &str = "accept-and-start";
const STILL_OFF: &str = "rust-analyzer is off. rust-toolchain.toml changed";

impl Repo {
    fn cant_save_the_review(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::reviews(&[changed_toolchain()], cx);
        let changed_file = changed(repo.rust_server("changed"), "file", "rust-toolchain.toml");
        repo.server_is(changed_file, cx);
        assert!(!repo.sees(NOT_SAVED, cx));
        assert!(!repo.sees(ASK, cx));
        repo.cant_save();
        repo.click(ACCEPT, cx);
        repo
    }

    fn shows_the_failed_review(&self, cx: &mut TestAppContext) -> bool {
        [REVIEW, NOT_SAVED, ASK]
            .into_iter()
            .all(|part| self.sees(part, cx))
    }
}

#[gpui::test]
fn an_answer_tako_cant_save_starts_nothing(cx: &mut TestAppContext) {
    let repo = Repo::cant_save_the_review(cx);
    assert!(repo.shows_the_failed_review(cx));
    assert_eq!(repo.chosen().len(), 1);
    assert_eq!(repo.status(cx).as_deref(), Some(STILL_OFF));
    let started = repo.sent(method::LANGUAGE_SERVER_START);
    assert_eq!(started, Vec::<Value>::new());
}

#[gpui::test]
fn try_again_sends_the_same_answer_until_a_save_works(cx: &mut TestAppContext) {
    let repo = Repo::cant_save_the_review(cx);
    repo.click(ACCEPT, cx);
    assert!(repo.shows_the_failed_review(cx));
    repo.offers(first_choice());
    repo.click(ACCEPT, cx);
    assert!(!repo.sees(REVIEW, cx));
    let sent = repo.chosen();
    assert_eq!(sent.len(), 3);
    assert_eq!([&sent[1], &sent[2]], [&sent[0], &sent[0]]);
    assert_eq!(
        repo.status(cx).as_deref(),
        Some("rust-analyzer is reading the repo…")
    );
}

#[gpui::test]
fn not_now_and_esc_close_the_review_after_a_failed_save(cx: &mut TestAppContext) {
    let repo = Repo::cant_save_the_review(cx);
    repo.click("not-now", cx);
    assert!(!repo.sees(REVIEW, cx));
    repo.click(BUTTON, cx);
    assert!(repo.sees(REVIEW, cx));
    assert!(!repo.sees(NOT_SAVED, cx));
    repo.click(ACCEPT, cx);
    assert!(repo.shows_the_failed_review(cx));
    repo.press("escape", cx);
    assert!(!repo.sees(REVIEW, cx));
    assert_eq!(repo.chosen().len(), 2);
    assert_eq!(repo.status(cx).as_deref(), Some(STILL_OFF));
}

#[gpui::test]
fn a_file_that_changed_again_shows_before_you_accept_it(cx: &mut TestAppContext) {
    let repo = Repo::cant_save_the_review(cx);
    let saved = |files| choices(json!("everywhere"), json!("your_folder"), files);
    let new = changed(saved(&[changed_toolchain()]), "digest", "two");
    repo.offers(new.clone());
    repo.harness.takod.fail_with(
        method::LANGUAGE_SERVER_CHOOSE,
        RpcError::new(code::TRUST_CHANGED, "the program files changed"),
    );
    repo.click(ACCEPT, cx);
    assert!(repo.sees(REVIEW, cx));
    assert!(!repo.sees(NOT_SAVED, cx));
    repo.offers(new);
    repo.click(ACCEPT, cx);
    assert_eq!(repo.chosen()[2]["digest"], "two");
}

#[gpui::test]
fn ask_an_agent_gets_why_the_answer_isnt_saved(cx: &mut TestAppContext) {
    let repo = Repo::cant_save_the_review(cx);
    repo.harness
        .takod
        .fail_with(method::ERROR_ASK, RpcError::internal("no agent"));
    repo.click(ASK, cx);
    let asked = &repo.sent(method::ERROR_ASK)[0];
    let source = json!({"kind": "file", "path": repo.file(RETRY)});
    assert_eq!(asked["source"], source);
    assert_eq!(
        asked["shown"]["message"],
        "tako couldn't save your answer: No space left on device"
    );
    assert!(repo.sees(CANT_ASK, cx));
    assert!(repo.shows_the_failed_review(cx));
}

#[gpui::test]
fn ask_an_agent_keeps_your_unsaved_answers_for_the_choice(cx: &mut TestAppContext) {
    let repo = Repo::reviews_with_kept_answers(cx);
    repo.cant_save();
    repo.click(ACCEPT, cx);
    repo.ask_an_agent_and_come_back(cx);
    assert_eq!(answers(&repo.change_and_save(cx)), KEPT);
}
