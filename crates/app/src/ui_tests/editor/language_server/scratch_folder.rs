use super::plain_folder::first_choice;
use super::*;

const CARD: &str = "scratch-folders-choice";
const START: &str = "start-in-scratch-folders";
const KEEP_IT_OFF: &str = "keep-it-off";

impl Repo {
    fn in_a_scratch_folder(state: &str, cx: &mut TestAppContext) -> Repo {
        let is_scratch = |repo: &Repo, info: &mut Value| info["scratch"] = json!(repo.folder);
        Repo::in_a_folder(state, is_scratch, cx)
    }

    fn offers_in_scratch(&self, choices: Value) {
        let takod = &self.harness.takod;
        takod.set_reply(method::LANGUAGE_SERVER_CHOICES, choices);
    }
}

fn config_that_runs_a_program() -> Value {
    json!({
        "path": ".cargo/config.toml",
        "diff": [{"change": "added", "text": "[build]"}],
        "problem": null,
        "repo_programs": [{"name": "tools/rustc.sh", "is_known": true}],
    })
}

#[gpui::test]
fn a_scratch_folder_asks_once_with_no_rows_to_pick(cx: &mut TestAppContext) {
    let repo = Repo::in_a_scratch_folder("ask", cx);
    repo.click(BUTTON, cx);
    assert!(repo.sees(CARD, cx));
    for part in [
        "language-server-choice",
        "program-files",
        "why-it-stays-off",
    ] {
        assert!(!repo.sees(part, cx), "{part}");
    }
    repo.click(START, cx);
    assert_eq!(repo.chosen_answers(), [["your_folder", "off"]]);
    assert!(!repo.sees(CARD, cx));
}

#[gpui::test]
fn keep_it_off_is_an_answer_you_can_change(cx: &mut TestAppContext) {
    let repo = Repo::in_a_scratch_folder("ask", cx);
    repo.click(BUTTON, cx);
    repo.click(KEEP_IT_OFF, cx);
    assert!(!repo.sees(CARD, cx));
    let saved = changed(first_choice(), "run_in", "off");
    repo.offers_in_scratch(changed(saved, "repo_code", "off"));
    let off = server(&repo.folder, "rust", "off");
    repo.server_is(changed(off, "reason", "your_choice"), cx);
    repo.click(BUTTON, cx);
    repo.click(START, cx);
    let expected = [["off", "off"], ["your_folder", "off"]];
    assert_eq!(repo.chosen_answers(), expected);
}

#[gpui::test]
fn esc_answers_nothing_for_scratch_folders(cx: &mut TestAppContext) {
    let repo = Repo::in_a_scratch_folder("ask", cx);
    repo.click(BUTTON, cx);
    repo.press("escape", cx);
    assert!(!repo.sees(CARD, cx));
    assert!(repo.chosen_answers().is_empty());
}

#[gpui::test]
fn an_answer_for_scratch_folders_that_isnt_saved_says_why(cx: &mut TestAppContext) {
    let repo = Repo::in_a_scratch_folder("ask", cx);
    let takod = &repo.harness.takod;
    let full = RpcError::internal("No space left on device");
    takod.fail_with(method::LANGUAGE_SERVER_CHOOSE, full);
    repo.click(BUTTON, cx);
    repo.click(KEEP_IT_OFF, cx);
    for part in [CARD, "failed-save", "ask-about-failed-save"] {
        assert!(repo.sees(part, cx), "{part}");
    }
    let starting = server(&repo.folder, "rust", "starting");
    takod.set_reply(method::LANGUAGE_SERVER_CHOOSE, starting);
    repo.click(START, cx);
    assert!(!repo.sees(CARD, cx));
    let expected = [["off", "off"], ["your_folder", "off"]];
    assert_eq!(repo.chosen_answers(), expected);
}

#[gpui::test]
fn you_see_the_program_files_you_accept_in_a_scratch_folder(cx: &mut TestAppContext) {
    let repo = Repo::in_a_scratch_folder("ask", cx);
    let files = json!([config_that_runs_a_program()]);
    repo.offers_in_scratch(changed(first_choice(), "program_files", files));
    repo.click(BUTTON, cx);
    for part in ["program-files", "program-warning", "why-it-stays-off"] {
        assert!(repo.sees(part, cx), "{part}");
    }
}
