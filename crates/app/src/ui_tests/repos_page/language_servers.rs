use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::language_server::{
    Language, LanguageServerChoices, ProgramFile, RepoProgram, RunIn,
};
use tako_protocol::trust::{DiffLine, LineChange};

use super::*;

const CARD: &str = "language-server-choice";
const CONFIG: &str = ".cargo/config.toml";
const EVERYWHERE: &str = "choice-In your folder and in worktrees";
const YOUR_FOLDER: &str = "choice-In your folder";
const NOT_SAVED: &str = "language-server-not-saved";

fn program_file(path: &str, change: LineChange, program: Option<&str>) -> ProgramFile {
    let program = program.map(|name| RepoProgram {
        name: name.to_string(),
        is_known: true,
    });
    ProgramFile {
        path: PathBuf::from(path),
        diff: vec![DiffLine {
            change,
            text: "[build]".to_string(),
        }],
        problem: None,
        repo_programs: program.into_iter().collect(),
    }
}

fn rust(run_in: RunIn, repo_code: RunIn, files: &[ProgramFile]) -> LanguageServerChoices {
    LanguageServerChoices {
        language: Language::Rust,
        has_repo: true,
        run_in: Some(run_in),
        repo_code: Some(repo_code),
        digest: "one".to_string(),
        program_files: files.to_vec(),
    }
}

fn accepted() -> ProgramFile {
    program_file(CONFIG, LineChange::Same, None)
}

fn changed() -> ProgramFile {
    program_file(CONFIG, LineChange::Added, None)
}

fn takod_with(choices: LanguageServerChoices, accepted_files: u32) -> Arc<FakeTakod> {
    let takod = fake_takod();
    takod.set_server_in_a_repo(choices, accepted_files);
    takod
}

fn runs_in_your_folder(cx: &mut TestAppContext) -> Harness {
    let choices = rust(RunIn::YourFolder, RunIn::Off, &[accepted()]);
    open_with(takod_with(choices, 1), cx)
}

fn with_a_changed_file(cx: &mut TestAppContext) -> Harness {
    let choices = rust(RunIn::YourFolder, RunIn::Off, &[changed()]);
    open_with(takod_with(choices, 0), cx)
}

fn pick(harness: &Harness, menu: &'static str, answer: &'static str, cx: &mut TestAppContext) {
    harness.click(menu, cx);
    harness.click(answer, cx);
}

fn chosen(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::LANGUAGE_SERVER_CHOOSE_IN_A_REPO)
}

fn answer(run_in: &str, repo_code: &str) -> Value {
    json!({
        "repo": API, "language": "rust", "run_in": run_in, "repo_code": repo_code,
        "digest": "one", "shown_run_in": "your_folder", "shown_repo_code": "off",
    })
}

fn cant_save(harness: &Harness, error: RpcError) {
    let choose = method::LANGUAGE_SERVER_CHOOSE_IN_A_REPO;
    harness.takod.fail_with(choose, error);
}

#[gpui::test]
fn only_a_language_you_chose_for_has_a_row(cx: &mut TestAppContext) {
    let harness = runs_in_your_folder(cx);
    assert!(harness.is_on_screen("language-server-Rust", cx));
    assert!(harness.is_on_screen("show-program-files-Rust", cx));
    assert!(!harness.is_on_screen("language-server-TypeScript", cx));
    let none = open(cx);
    assert!(!none.is_on_screen("language-server-Rust", cx));
}

#[gpui::test]
fn a_server_that_is_off_shows_only_where_it_runs(cx: &mut TestAppContext) {
    let off = LanguageServerChoices {
        language: Language::Typescript,
        ..rust(RunIn::Off, RunIn::Off, &[])
    };
    let harness = open_with(takod_with(off, 0), cx);
    assert!(harness.is_on_screen("where-typescript-runs", cx));
    assert!(!harness.is_on_screen("repo-code-of-typescript", cx));
}

#[gpui::test]
fn off_saves_at_once_also_with_a_file_you_didnt_accept(cx: &mut TestAppContext) {
    let harness = with_a_changed_file(cx);
    pick(&harness, "where-rust-runs", "choice-Off", cx);
    assert!(!harness.is_on_screen(CARD, cx));
    assert_eq!(chosen(&harness), [answer("off", "off")]);
}

#[gpui::test]
fn an_answer_saves_at_once_when_you_accepted_every_file(cx: &mut TestAppContext) {
    let harness = runs_in_your_folder(cx);
    pick(&harness, "where-rust-runs", EVERYWHERE, cx);
    assert!(!harness.is_on_screen(CARD, cx));
    assert_eq!(chosen(&harness), [answer("everywhere", "off")]);
}

#[gpui::test]
fn a_file_you_didnt_accept_opens_the_card_and_saves_nothing(cx: &mut TestAppContext) {
    let harness = with_a_changed_file(cx);
    pick(&harness, "where-rust-runs", EVERYWHERE, cx);
    assert!(harness.is_on_screen(CARD, cx));
    assert!(harness.is_on_screen("program-file-.cargo/config.toml", cx));
    assert!(chosen(&harness).is_empty());
    harness.click("save-choice", cx);
    assert!(!harness.is_on_screen(CARD, cx));
    assert_eq!(chosen(&harness), [answer("everywhere", "off")]);
}

#[gpui::test]
fn an_empty_file_you_never_saw_opens_the_card_too(cx: &mut TestAppContext) {
    let mut empty = accepted();
    empty.diff.clear();
    let choices = rust(RunIn::YourFolder, RunIn::Off, &[empty]);
    let harness = open_with(takod_with(choices, 0), cx);
    pick(&harness, "where-rust-runs", EVERYWHERE, cx);
    assert!(harness.is_on_screen(CARD, cx));
    assert!(chosen(&harness).is_empty());
}

#[gpui::test]
fn never_opens_the_card_when_it_keeps_the_server_off(cx: &mut TestAppContext) {
    let runs_a_program = program_file(CONFIG, LineChange::Same, Some("tools/rustc.sh"));
    let choices = rust(RunIn::YourFolder, RunIn::YourFolder, &[runs_a_program]);
    let harness = open_with(takod_with(choices, 1), cx);
    assert!(!harness.is_on_screen("why-the-server-stays-off", cx));
    pick(&harness, "repo-code-of-rust", "choice-Never", cx);
    assert!(harness.is_on_screen("why-it-stays-off", cx));
    assert!(chosen(&harness).is_empty());
}

#[gpui::test]
fn the_page_says_why_a_server_is_off(cx: &mut TestAppContext) {
    let runs_a_program = program_file(CONFIG, LineChange::Same, Some("tools/rustc.sh"));
    let choices = rust(RunIn::Everywhere, RunIn::Off, &[runs_a_program]);
    let harness = open_with(takod_with(choices, 1), cx);
    assert!(harness.is_on_screen("why-the-server-stays-off", cx));
}

#[gpui::test]
fn code_cant_run_where_the_server_doesnt(cx: &mut TestAppContext) {
    let harness = runs_in_your_folder(cx);
    pick(&harness, "repo-code-of-rust", EVERYWHERE, cx);
    assert!(harness.is_on_screen("choice-menu", cx));
    assert!(chosen(&harness).is_empty());
    harness.click(YOUR_FOLDER, cx);
    assert_eq!(chosen(&harness), [answer("your_folder", "your_folder")]);
}

#[gpui::test]
fn a_file_that_changed_since_the_page_read_it_opens_the_card(cx: &mut TestAppContext) {
    let harness = runs_in_your_folder(cx);
    let api = Path::new("/Users/example/work/api-fix");
    cant_save(&harness, RpcError::trust_changed(api, None, "two"));
    let new = LanguageServerChoices {
        digest: "two".to_string(),
        ..rust(RunIn::YourFolder, RunIn::Off, &[changed()])
    };
    harness.takod.set_server_in_a_repo(new, 0);
    pick(&harness, "where-rust-runs", EVERYWHERE, cx);
    assert!(harness.is_on_screen(CARD, cx));
    harness
        .takod
        .answer_again(method::LANGUAGE_SERVER_CHOOSE_IN_A_REPO);
    harness.click("save-choice", cx);
    let sent = chosen(&harness).pop().unwrap();
    assert_eq!(sent["digest"], "two");
    assert_eq!(sent["run_in"], "everywhere");
}

#[gpui::test]
fn a_save_that_fails_says_why_under_the_row(cx: &mut TestAppContext) {
    let harness = runs_in_your_folder(cx);
    cant_save(&harness, RpcError::internal("No space left on device"));
    pick(&harness, "where-rust-runs", "choice-Off", cx);
    assert!(harness.is_on_screen(NOT_SAVED, cx));
    assert!(harness.is_on_screen("repo-code-of-rust", cx));
    harness
        .takod
        .answer_again(method::LANGUAGE_SERVER_CHOOSE_IN_A_REPO);
    pick(&harness, "where-rust-runs", "choice-Off", cx);
    assert!(!harness.is_on_screen(NOT_SAVED, cx));
}

#[gpui::test]
fn show_opens_the_card_and_escape_closes_it(cx: &mut TestAppContext) {
    let harness = runs_in_your_folder(cx);
    harness.click("show-program-files-Rust", cx);
    assert!(harness.is_on_screen(CARD, cx));
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen(CARD, cx));
    harness.click("show-program-files-Rust", cx);
    harness.click("cancel-choice", cx);
    assert!(!harness.is_on_screen(CARD, cx));
    assert!(chosen(&harness).is_empty());
}

#[gpui::test]
fn asking_an_agent_keeps_your_answers(cx: &mut TestAppContext) {
    let harness = with_a_changed_file(cx);
    pick(&harness, "where-rust-runs", EVERYWHERE, cx);
    cant_save(&harness, RpcError::internal("No space left on device"));
    harness.click("save-choice", cx);
    assert!(harness.is_on_screen("failed-save", cx));
    harness.click("ask-about-failed-save", cx);
    let asked = last(&harness, method::ERROR_ASK);
    assert_eq!(asked["source"], json!({"kind": "repo_settings"}));
    let why = "tako couldn't save your choice: No space left on device";
    assert_eq!(asked["shown"]["message"], why);

    harness.click("page-bots", cx);
    assert!(!harness.is_on_screen(CARD, cx));
    harness.click("page-repos", cx);
    assert!(harness.is_on_screen(CARD, cx));
    assert!(!harness.is_on_screen("failed-save", cx));
    assert!(harness.is_on_screen("answers-not-saved-yet", cx));
    harness
        .takod
        .answer_again(method::LANGUAGE_SERVER_CHOOSE_IN_A_REPO);
    harness.click("save-choice", cx);
    let sent = chosen(&harness).pop().unwrap();
    assert_eq!(sent, answer("everywhere", "off"));
    assert!(!harness.is_on_screen(CARD, cx));
}

#[gpui::test]
fn the_card_stays_when_a_file_of_yours_changes(cx: &mut TestAppContext) {
    let harness = with_a_changed_file(cx);
    pick(&harness, "where-rust-runs", EVERYWHERE, cx);
    definitions_changed(&harness, cx);
    assert!(harness.is_on_screen(CARD, cx));
    press(&harness, "escape", cx);
    assert!(!harness.is_on_screen(CARD, cx));
}

#[gpui::test]
fn choices_tako_cant_read_say_why(cx: &mut TestAppContext) {
    let takod = fake_takod();
    let gone = RpcError::not_found("folder of the repo", API);
    takod.fail_with(method::LANGUAGE_SERVER_CHOICES_IN_A_REPO, gone);
    let harness = open_with(takod, cx);
    assert!(harness.is_on_screen("cant-read-language-server", cx));
    assert!(!harness.is_on_screen("where-rust-runs", cx));
}

#[gpui::test]
fn a_refused_save_opens_no_card_after_you_leave_the_page(cx: &mut TestAppContext) {
    let harness = runs_in_your_folder(cx);
    let api = Path::new("/Users/example/work/api-fix");
    cant_save(&harness, RpcError::trust_changed(api, None, "two"));
    let window = harness.window(cx);
    window
        .update(cx, |workspace, window, cx| {
            let page = workspace.repos_page().clone();
            page.update(cx, |page, cx| {
                page.do_in_a_preview("run rust everywhere", window, cx);
                page.close();
            });
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(chosen(&harness), [answer("everywhere", "off")]);
    assert!(!harness.is_on_screen(CARD, cx));
}

#[gpui::test]
fn you_cant_pick_again_until_the_last_pick_is_saved(cx: &mut TestAppContext) {
    let harness = runs_in_your_folder(cx);
    let window = harness.window(cx);
    window
        .update(cx, |workspace, window, cx| {
            let page = workspace.repos_page().clone();
            page.update(cx, |page, cx| {
                page.do_in_a_preview("run rust everywhere", window, cx);
                page.do_in_a_preview("turn rust off", window, cx);
            });
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(chosen(&harness), [answer("everywhere", "off")]);
    pick(&harness, "where-rust-runs", "choice-Off", cx);
    assert_eq!(chosen(&harness).len(), 2);
}

#[gpui::test]
fn a_choice_that_changed_in_the_file_shows_and_isnt_an_error(cx: &mut TestAppContext) {
    let harness = runs_in_your_folder(cx);
    let key = vec!["language_servers".to_string()];
    cant_save(&harness, RpcError::settings_conflict(key, Value::Null));
    let off = rust(RunIn::Off, RunIn::Off, &[accepted()]);
    harness.takod.set_server_in_a_repo(off, 1);
    pick(&harness, "where-rust-runs", EVERYWHERE, cx);
    assert!(!harness.is_on_screen(NOT_SAVED, cx));
    assert!(!harness.is_on_screen(CARD, cx));
    assert!(!harness.is_on_screen("repo-code-of-rust", cx));
}

#[gpui::test]
fn a_late_refusal_keeps_the_card_you_have_open(cx: &mut TestAppContext) {
    let takod = takod_with(rust(RunIn::YourFolder, RunIn::Off, &[accepted()]), 1);
    let typescript = LanguageServerChoices {
        language: Language::Typescript,
        ..rust(RunIn::YourFolder, RunIn::Off, &[changed()])
    };
    takod.set_server_in_a_repo(typescript, 0);
    let harness = open_with(takod, cx);
    let api = Path::new("/Users/example/work/api-fix");
    cant_save(&harness, RpcError::trust_changed(api, None, "two"));
    let window = harness.window(cx);
    window
        .update(cx, |workspace, window, cx| {
            let page = workspace.repos_page().clone();
            page.update(cx, |page, cx| {
                page.do_in_a_preview("run rust everywhere", window, cx);
                page.do_in_a_preview("typescript's files", window, cx);
            });
        })
        .unwrap();
    cx.run_until_parked();
    let shown = window
        .update(cx, |workspace, _, cx| {
            workspace.repos_page().read(cx).card_title()
        })
        .unwrap();
    assert_eq!(shown.unwrap(), "When may TypeScript run in api?");
    assert!(harness.is_on_screen(NOT_SAVED, cx));
}
