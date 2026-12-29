use gpui::{Size, px, size};
use tako_protocol::code;

use super::*;

mod answers_not_saved_yet;
mod kept_answers;
mod review_not_saved;

const FITS_THE_CARD: Size<Pixels> = size(px(1440.), px(900.));
const CHOICE: &str = "language-server-choice";
const REVIEW: &str = "program-file-review";
const EVERYWHERE: &str = "where-it-runs-2";
const YOUR_FOLDER: &str = "where-it-runs-1";
const OFF: &str = "where-it-runs-0";
const CODE_IN_YOUR_FOLDER: &str = "repo-code-1";
const CODE_EVERYWHERE: &str = "repo-code-2";
const WHY_NOT_CODE_IN_YOUR_FOLDER: &str = "repo-code-1-cant-pick";
const WHY_NOT_CODE_EVERYWHERE: &str = "repo-code-2-cant-pick";
const NOT_SAVED: &str = "failed-save";
const ASK: &str = "ask-about-failed-save";
const CANT_ASK: &str = "cant-ask-about-failed-save";

fn lines(changes: &[(&str, &str)]) -> Value {
    let line = |(change, text): &(&str, &str)| json!({"change": change, "text": text});
    changes.iter().map(line).collect()
}

fn program_file(path: &str, diff: Value) -> Value {
    json!({"path": path, "diff": diff, "problem": null, "repo_programs": []})
}

fn choices(run_in: Value, repo_code: Value, files: &[Value]) -> Value {
    json!({
        "language": "rust",
        "has_repo": true,
        "run_in": run_in,
        "repo_code": repo_code,
        "digest": "one",
        "program_files": files,
    })
}

fn changed_toolchain() -> Value {
    let diff = lines(&[
        ("same", "[toolchain]"),
        ("removed", "channel = \"1.92.0\""),
        ("added", "channel = \"nightly\""),
    ]);
    program_file("rust-toolchain.toml", diff)
}

impl Repo {
    fn offers(&self, choices: Value) {
        let takod = &self.harness.takod;
        takod.set_reply(method::LANGUAGE_SERVER_CHOICES, choices);
        let starting = self.rust_server("starting");
        takod.set_reply(method::LANGUAGE_SERVER_CHOOSE, starting);
    }

    fn chosen(&self) -> Vec<Value> {
        self.sent(method::LANGUAGE_SERVER_CHOOSE)
    }

    fn cant_save(&self) {
        self.harness.takod.fail_with(
            method::LANGUAGE_SERVER_CHOOSE,
            RpcError::internal("No space left on device"),
        );
    }

    fn asks(choices: Value, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_server("rust", "ask", cx);
        repo.mouse(cx, |window| window.simulate_resize(FITS_THE_CARD));
        repo.offers(choices);
        repo.click(BUTTON, cx);
        repo
    }

    fn reviews(files: &[Value], cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_server("rust", "changed", cx);
        repo.offers(choices(json!("everywhere"), json!("your_folder"), files));
        repo.click(BUTTON, cx);
        repo
    }
}

fn first_choice() -> Value {
    choices(Value::Null, Value::Null, &[])
}

fn title_for_a_repo(id: &str, cx: &mut TestAppContext) -> String {
    let has_the_id = |_: &Repo, info: &mut Value| info["repos"][0]["repo"] = json!(id);
    let repo = Repo::in_a_folder("ask", has_the_id, cx);
    repo.offers(first_choice());
    repo.click(BUTTON, cx);
    assert!(repo.sees(CHOICE, cx));
    repo.card_title(cx).unwrap()
}

#[gpui::test]
fn choose_starts_with_worktrees_and_never(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    assert!(repo.sees(CHOICE, cx));
    assert!(!repo.sees("program-files", cx));
    repo.click("save-choice", cx);
    let sent = json!({
        "session": "api",
        "path": repo.file(RETRY),
        "run_in": "everywhere",
        "repo_code": "off",
        "digest": "one",
    });
    assert_eq!(repo.chosen(), [sent]);
    assert!(!repo.sees(CHOICE, cx));
    assert_eq!(
        repo.status(cx).as_deref(),
        Some("rust-analyzer is reading the repo…")
    );
}

#[gpui::test]
fn a_repo_with_no_remote_is_named_by_its_folder(cx: &mut TestAppContext) {
    let title = title_for_a_repo("local/9f2c4e1b7a3d5c80", cx);
    assert_eq!(title, "When may rust-analyzer run in api?");
}

#[gpui::test]
fn a_repo_with_a_remote_keeps_its_own_name(cx: &mut TestAppContext) {
    let title = title_for_a_repo("github.com/acme/backend", cx);
    assert_eq!(title, "When may rust-analyzer run in backend?");
}

#[gpui::test]
fn your_picks_go_to_takod(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.click(CODE_EVERYWHERE, cx);
    repo.click(YOUR_FOLDER, cx);
    repo.click("save-choice", cx);
    let sent = &repo.chosen()[0];
    assert_eq!(sent["run_in"], "your_folder");
    assert_eq!(sent["repo_code"], "your_folder");
}

#[gpui::test]
fn the_repos_code_cant_run_where_the_server_doesnt(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.click(OFF, cx);
    repo.click(CODE_IN_YOUR_FOLDER, cx);
    repo.click("save-choice", cx);
    let sent = &repo.chosen()[0];
    assert_eq!(sent["run_in"], "off");
    assert_eq!(sent["repo_code"], "off");
}

#[gpui::test]
fn a_gray_answer_says_why_and_a_click_on_it_changes_nothing(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    assert!(!repo.sees(WHY_NOT_CODE_IN_YOUR_FOLDER, cx));
    assert!(!repo.sees(WHY_NOT_CODE_EVERYWHERE, cx));
    repo.click(YOUR_FOLDER, cx);
    assert!(!repo.sees(WHY_NOT_CODE_IN_YOUR_FOLDER, cx));
    assert!(repo.sees(WHY_NOT_CODE_EVERYWHERE, cx));
    repo.click(CODE_EVERYWHERE, cx);
    repo.click(OFF, cx);
    assert!(repo.sees(WHY_NOT_CODE_IN_YOUR_FOLDER, cx));
    assert!(repo.sees(WHY_NOT_CODE_EVERYWHERE, cx));
    repo.click(CODE_IN_YOUR_FOLDER, cx);
    repo.click(EVERYWHERE, cx);
    assert!(!repo.sees(WHY_NOT_CODE_EVERYWHERE, cx));
    repo.click("save-choice", cx);
    let sent = &repo.chosen()[0];
    assert_eq!(sent["run_in"], "everywhere");
    assert_eq!(sent["repo_code"], "off");
}

#[gpui::test]
fn a_choice_tako_cant_save_keeps_your_answers(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.click(YOUR_FOLDER, cx);
    repo.click(CODE_IN_YOUR_FOLDER, cx);
    assert!(!repo.sees(NOT_SAVED, cx));
    assert!(!repo.sees(ASK, cx));
    repo.cant_save();
    repo.click("save-choice", cx);
    assert!(repo.sees(CHOICE, cx));
    assert!(repo.sees(NOT_SAVED, cx));
    repo.click("save-choice", cx);
    assert!(repo.sees(NOT_SAVED, cx));
    repo.offers(first_choice());
    repo.click("save-choice", cx);
    assert!(!repo.sees(CHOICE, cx));
    let sent = repo.chosen();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[2]["run_in"], "your_folder");
    assert_eq!(sent[2]["repo_code"], "your_folder");
    assert_eq!(sent[2], sent[0]);
}

#[gpui::test]
fn you_can_change_your_answers_after_a_failed_save(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.cant_save();
    repo.click("save-choice", cx);
    repo.click(YOUR_FOLDER, cx);
    assert!(repo.sees(NOT_SAVED, cx));
    repo.click("save-choice", cx);
    assert_eq!(repo.chosen()[1]["run_in"], "your_folder");
    repo.click("cancel-choice", cx);
    repo.click(BUTTON, cx);
    assert!(repo.sees(CHOICE, cx));
    assert!(!repo.sees(NOT_SAVED, cx));
}

#[gpui::test]
fn ask_an_agent_gets_why_the_choice_isnt_saved(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.cant_save();
    repo.click("save-choice", cx);
    repo.harness
        .takod
        .fail_with(method::ERROR_ASK, RpcError::internal("no agent"));
    repo.click(ASK, cx);
    let asked = &repo.sent(method::ERROR_ASK)[0];
    let source = json!({"kind": "file", "path": repo.file(RETRY)});
    assert_eq!(asked["source"], source);
    assert_eq!(asked["folder"], json!(repo.folder));
    assert_eq!(
        asked["shown"]["message"],
        "tako couldn't save your choice: No space left on device"
    );
    assert!(repo.sees(CANT_ASK, cx));
    assert!(repo.sees(NOT_SAVED, cx));
}

#[gpui::test]
fn files_tako_cant_read_again_count_as_a_failed_save(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.click(YOUR_FOLDER, cx);
    let takod = &repo.harness.takod;
    takod.fail_with(
        method::LANGUAGE_SERVER_CHOOSE,
        RpcError::new(code::TRUST_CHANGED, "the program files changed"),
    );
    takod.fail_with(
        method::LANGUAGE_SERVER_CHOICES,
        RpcError::internal("Can't look for program files"),
    );
    repo.click("save-choice", cx);
    assert!(repo.sees(NOT_SAVED, cx));
}

#[gpui::test]
fn change_starts_with_your_last_answer(cx: &mut TestAppContext) {
    let last = choices(json!("your_folder"), json!("your_folder"), &[]);
    let repo = Repo::asks(last, cx);
    repo.click("save-choice", cx);
    assert_eq!(repo.chosen()[0]["run_in"], "your_folder");
    assert_eq!(repo.chosen()[0]["repo_code"], "your_folder");
}

#[gpui::test]
fn cancel_and_esc_change_nothing(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.click("cancel-choice", cx);
    assert!(!repo.sees(CHOICE, cx));
    repo.click(BUTTON, cx);
    assert!(repo.sees(CHOICE, cx));
    repo.press("escape", cx);
    assert!(!repo.sees(CHOICE, cx));
    assert_eq!(repo.chosen(), Vec::<Value>::new());
    repo.type_text("x", cx);
    assert!(repo.text(cx).unwrap().starts_with('x'));
}

#[gpui::test]
fn typing_under_a_card_doesnt_change_the_text(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.type_text("x", cx);
    assert_eq!(repo.text(cx).as_deref(), Some(RETRY_TEXT));
}

#[gpui::test]
fn a_program_from_the_repo_says_what_never_does(cx: &mut TestAppContext) {
    let mut config = program_file(".cargo/config.toml", lines(&[("added", "[build]")]));
    config["repo_programs"] = json!([{"name": "tools/rustc.sh", "is_known": true}]);
    let repo = Repo::asks(choices(Value::Null, Value::Null, &[config]), cx);
    assert!(repo.sees("program-warning", cx));
    assert!(repo.sees("why-it-stays-off", cx));
    repo.click(CODE_EVERYWHERE, cx);
    assert!(!repo.sees("why-it-stays-off", cx));
}

#[gpui::test]
fn a_setting_tako_cant_follow_says_that_it_counts(cx: &mut TestAppContext) {
    let mut config = program_file(".cargo/config.toml", lines(&[("added", "[build]")]));
    config["repo_programs"] = json!([{"name": "sh -c tools/a", "is_known": false}]);
    let repo = Repo::asks(choices(Value::Null, Value::Null, &[config]), cx);
    assert!(repo.sees("program-warning", cx));
    assert!(repo.sees("why-it-stays-off", cx));
    repo.click(CODE_EVERYWHERE, cx);
    assert!(repo.sees("program-warning", cx));
    assert!(!repo.sees("why-it-stays-off", cx));
}

#[gpui::test]
fn a_file_tako_cant_show_says_why(cx: &mut TestAppContext) {
    let mut broken = program_file("rust-toolchain.toml", json!([]));
    broken["problem"] = json!("It isn't text.");
    let repo = Repo::reviews(&[broken], cx);
    assert!(repo.sees(CHOICE, cx));
    assert!(repo.sees("program-warning", cx));
}

#[gpui::test]
fn files_that_change_while_you_choose_load_again(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.click(YOUR_FOLDER, cx);
    repo.harness.takod.fail_with(
        method::LANGUAGE_SERVER_CHOOSE,
        RpcError::new(code::TRUST_CHANGED, "the program files changed"),
    );
    let new = choices(Value::Null, Value::Null, &[changed_toolchain()]);
    let new = changed(new, "digest", "two");
    repo.harness
        .takod
        .set_reply(method::LANGUAGE_SERVER_CHOICES, new.clone());
    repo.click("save-choice", cx);
    assert!(repo.sees(CHOICE, cx));
    assert!(repo.sees("program-files", cx));
    repo.offers(new);
    repo.click("save-choice", cx);
    let sent = &repo.chosen()[1];
    assert_eq!(sent["digest"], "two");
    assert_eq!(sent["run_in"], "your_folder");
    assert!(!repo.sees(CHOICE, cx));
}

#[gpui::test]
fn review_shows_what_changed_and_accept_keeps_your_choice(cx: &mut TestAppContext) {
    let repo = Repo::reviews(&[changed_toolchain()], cx);
    assert!(repo.sees(REVIEW, cx));
    repo.click("accept-and-start", cx);
    let sent = &repo.chosen()[0];
    assert_eq!(sent["run_in"], "everywhere");
    assert_eq!(sent["repo_code"], "your_folder");
    assert_eq!(sent["digest"], "one");
    assert!(!repo.sees(REVIEW, cx));
}

#[gpui::test]
fn not_now_keeps_the_server_off(cx: &mut TestAppContext) {
    let repo = Repo::reviews(&[changed_toolchain()], cx);
    repo.click("not-now", cx);
    assert!(!repo.sees(REVIEW, cx));
    assert_eq!(repo.chosen(), Vec::<Value>::new());
    assert!(repo.sees(BUTTON, cx));
}

#[gpui::test]
fn several_changed_files_show_in_the_choice(cx: &mut TestAppContext) {
    let config = program_file(".cargo/config.toml", lines(&[("added", "[build]")]));
    let repo = Repo::reviews(&[changed_toolchain(), config], cx);
    assert!(!repo.sees(REVIEW, cx));
    assert!(repo.sees(CHOICE, cx));
    assert!(repo.sees("program-file-rust-toolchain.toml", cx));
    assert!(repo.sees("program-file-.cargo/config.toml", cx));
}

#[gpui::test]
fn another_file_closes_the_card(cx: &mut TestAppContext) {
    let repo = Repo::asks(first_choice(), cx);
    repo.open_path(repo.file(TIME), cx);
    assert!(!repo.sees(CHOICE, cx));
    assert!(!repo.sees(EVERYWHERE, cx));
}
