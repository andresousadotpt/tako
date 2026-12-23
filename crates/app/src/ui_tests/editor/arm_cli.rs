use super::shells::shows_a_shell;
use super::*;

const NET: &str = "lib/net.ts";

fn with_unsaved_text_and_an_arm_that_can_open(cx: &mut TestAppContext) -> Repo {
    cx.executor().allow_parking();
    let repo = Repo::with_two_files(cx);
    let mut session = info("api", &repo.folder, &repo.worktree);
    session["arms"][0]["has_agent_session"] = json!(true);
    let takod = &repo.harness.takod;
    takod.notify_app(method::SESSION_CHANGED, Some(session));
    cx.run_until_parked();
    repo.click("path-0-0", cx);
    repo.type_text("mine ", cx);
    repo
}

fn open_the_cli(repo: &Repo, cx: &mut TestAppContext) {
    repo.click("open-in-terminal", cx);
    repo.click("terminal-box-button", cx);
    assert_eq!(repo.harness.calls_to(method::TERMINAL_OPEN), 1);
}

#[gpui::test]
fn it_asks_about_unsaved_text_before_the_cli_shows(cx: &mut TestAppContext) {
    let repo = with_unsaved_text_and_an_arm_that_can_open(cx);
    open_the_cli(&repo, cx);
    assert_eq!(repo.asks_about(cx), [NET]);
    assert!(repo.sees("editor", cx));
    repo.click("dont-save", cx);
    assert!(!repo.sees("editor", cx));
    assert!(shows_a_shell(&repo, cx));
}

#[gpui::test]
fn cancel_keeps_the_file_open(cx: &mut TestAppContext) {
    let repo = with_unsaved_text_and_an_arm_that_can_open(cx);
    open_the_cli(&repo, cx);
    repo.click("cancel-leaving", cx);
    assert!(repo.sees("editor", cx));
    assert_eq!(repo.unsaved(cx), [NET]);
}
