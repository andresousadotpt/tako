use super::*;
use crate::editor::open_files::FileKey;
use crate::ui_tests::editor::menu::right_click_in_the_text;

const LIST: &str = "problems";
const CARD: &str = "problem-card";
const TIME_FILE: &str = "path-0-2";
const JOBS: &str = "src/jobs.rs";
const JOBS_TEXT: &str = "fn run() {}\nfn stop() {}\n";

fn problem(line: u32, column: u32, severity: &str, message: &str, code: Option<&str>) -> Value {
    json!({
        "start": {"line": line, "column": column},
        "end": {"line": line, "column": column + 1},
        "severity": severity,
        "message": message,
        "code": code,
    })
}

fn import() -> Value {
    problem(0, 9, "hint", "'sleep' is unused.", Some("6133"))
}

fn call() -> Value {
    problem(2, 6, "error", "Cannot find name 'sleep'.", Some("2304"))
}

pub fn with_problems_in_two_files(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.click(TIME_FILE, cx);
    let time = problem(1, 26, "warning", "This is slow.\nVery slow.", None);
    repo.has_problems(TIME, Some(1), json!([time]), cx);
    repo.click(TYPESCRIPT_FILE, cx);
    repo.has_problems(NET, Some(1), json!([import(), call()]), cx);
    repo
}

fn in_a_checked_repo(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_a_server("rust", "running", cx);
    fs::write(repo.file(JOBS), JOBS_TEXT).unwrap();
    let checks = changed(repo.rust_server("running"), "repo_code", true);
    repo.harness
        .takod
        .set_reply(method::LANGUAGE_SERVER_OPEN, checks.clone());
    repo.server_is(checks, cx);
    let stop = problem(1, 3, "error", "stop is wrong", Some("E0308"));
    repo.has_problems(JOBS, None, json!([stop]), cx);
    repo
}

impl Repo {
    fn has_problems(
        &self,
        path: &str,
        version: Option<i32>,
        problems: Value,
        cx: &mut TestAppContext,
    ) {
        let path = self.file(path);
        let found = json!({"path": path, "version": version, "problems": problems});
        self.found(found, cx);
    }

    fn problems(&self, cx: &mut TestAppContext) -> Option<Vec<String>> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.problems_text())
    }

    fn card(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.problem_card_text())
    }

    fn why_none(&self, cx: &mut TestAppContext) -> [String; 3] {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| editor.why_no_problems(cx))
    }

    fn is_at(&self, which: &str, text: &str, caret: (u32, u32), cx: &mut TestAppContext) {
        assert_eq!(self.status(cx).as_deref(), Some(which));
        assert_eq!(self.text(cx).as_deref(), Some(text), "{which}");
        assert_eq!(self.caret(cx), caret, "{which}");
        assert!(self.card(cx).is_some(), "{which}");
    }

    fn close_the_file(&self, path: &str, cx: &mut TestAppContext) {
        let key = FileKey {
            session: SessionId("api".to_string()),
            path: self.file(path),
        };
        self.editor(cx).update(cx, |editor, cx| {
            editor.discard(&[key]);
            cx.notify();
        });
        cx.run_until_parked();
    }
}

#[gpui::test]
fn the_list_shows_the_problems_of_the_open_files_by_file(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("shift-cmd-m", cx);
    let shown = [
        "3 in open files",
        "lib/net.ts 2",
        "> 1 'sleep' is unused. ts(6133)",
        "  3 Cannot find name 'sleep'. ts(2304)",
        "lib/time.ts 1",
        "  2 This is slow.",
    ];
    assert_eq!(repo.problems(cx).unwrap(), shown);
    assert!(repo.sees("problem-row-0", cx));
    assert_eq!(repo.status(cx).as_deref(), Some("3 problems"));
}

#[gpui::test]
fn f8_goes_through_the_open_files_and_starts_again(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("f8", cx);
    repo.is_at("Problem 1 of 3", NET_TEXT, (0, 9), cx);
    assert_eq!(repo.card(cx).as_deref(), Some("'sleep' is unused."));
    repo.press("f8", cx);
    repo.is_at("Problem 2 of 3", NET_TEXT, (2, 6), cx);
    repo.press("f8", cx);
    repo.is_at("Problem 3 of 3", TIME_TEXT, (1, 25), cx);
    repo.press("f8", cx);
    repo.is_at("Problem 1 of 3", NET_TEXT, (0, 9), cx);
    assert!(repo.sees(CARD, cx));
    assert_eq!(repo.problems(cx), None);
}

#[gpui::test]
fn shift_f8_goes_the_other_way(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("shift-f8", cx);
    repo.is_at("Problem 3 of 3", TIME_TEXT, (1, 25), cx);
    repo.press("shift-f8", cx);
    repo.is_at("Problem 2 of 3", NET_TEXT, (2, 6), cx);
}

#[gpui::test]
fn two_problems_in_one_place_are_two_steps(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.has_problems(NET, Some(1), json!([call(), call(), call()]), cx);
    for which in ["Problem 1 of 3", "Problem 2 of 3", "Problem 3 of 3"] {
        repo.press("f8", cx);
        repo.is_at(which, NET_TEXT, (2, 6), cx);
    }
}

#[gpui::test]
fn f8_starts_from_your_caret(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("down", cx);
    repo.press("f8", cx);
    repo.is_at("Problem 2 of 3", NET_TEXT, (2, 6), cx);
}

#[gpui::test]
fn the_picked_row_follows_f8_and_the_list_stays(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("shift-cmd-m", cx);
    repo.press("f8 f8", cx);
    assert!(repo.problems(cx).unwrap()[3].starts_with("> 3"));
    repo.type_text("x", cx);
    assert!(repo.text(cx).unwrap().contains("xsleep(200)"));
    assert!(repo.sees(LIST, cx));
}

#[gpui::test]
fn the_keys_move_in_the_list_and_open_a_row(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("shift-cmd-m", cx);
    repo.press("down down down up down", cx);
    assert_eq!(repo.text(cx).as_deref(), Some(NET_TEXT));
    repo.press("enter", cx);
    repo.is_at("Problem 3 of 3", TIME_TEXT, (1, 25), cx);
    assert!(repo.problems(cx).unwrap()[5].starts_with("> 2"));
}

#[gpui::test]
fn a_click_on_the_count_opens_the_list_and_one_on_a_row_goes_there(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.click("status-note", cx);
    assert!(repo.sees(LIST, cx));
    repo.click("problem-row-1", cx);
    repo.is_at("Problem 2 of 3", NET_TEXT, (2, 6), cx);
    repo.click("next-problem", cx);
    repo.is_at("Problem 3 of 3", TIME_TEXT, (1, 25), cx);
    repo.click("close-problems", cx);
    assert!(!repo.sees(LIST, cx));
}

#[gpui::test]
fn esc_closes_the_card_and_then_the_list(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("shift-cmd-m", cx);
    repo.press("f8", cx);
    repo.press("escape", cx);
    assert_eq!(repo.card(cx), None);
    assert!(repo.sees(LIST, cx));
    repo.press("escape", cx);
    assert!(!repo.sees(LIST, cx));
    repo.press("right", cx);
    assert_eq!(repo.caret(cx), (0, 10));
}

#[gpui::test]
fn a_move_or_a_key_ends_the_step(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("f8", cx);
    repo.press("right", cx);
    assert_eq!(repo.card(cx), None);
    assert_eq!(repo.status(cx).as_deref(), Some("3 problems"));
    for key in ["x", "delete"] {
        repo.press("f8", cx);
        assert!(repo.card(cx).is_some());
        repo.press(key, cx);
        assert_eq!(repo.card(cx), None, "{key}");
        assert_eq!(repo.status(cx).as_deref(), Some("3 problems"), "{key}");
    }
}

#[gpui::test]
fn the_card_goes_when_the_problem_is_gone(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("f8 f8", cx);
    repo.has_problems(NET, Some(1), json!([call()]), cx);
    assert_eq!(repo.status(cx).as_deref(), Some("Problem 1 of 2"));
    repo.has_problems(NET, Some(1), json!([import()]), cx);
    assert_eq!(repo.card(cx), None);
    assert_eq!(repo.status(cx).as_deref(), Some("2 problems"));
}

#[gpui::test]
fn a_new_answer_keeps_the_problem_you_picked(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("shift-cmd-m down", cx);
    let above = problem(0, 0, "error", "This is new.", None);
    let found = json!([above, import(), call()]);
    repo.has_problems(NET, Some(1), found, cx);
    let shown = repo.problems(cx).unwrap();
    assert_eq!(shown[4], "> 3 Cannot find name 'sleep'. ts(2304)");
}

#[gpui::test]
fn a_file_that_closes_takes_its_problems_with_it(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.close_the_file(TIME, cx);
    repo.press("shift-cmd-m", cx);
    assert_eq!(repo.problems(cx).unwrap()[0], "2 in open files");
    repo.click(TIME_FILE, cx);
    assert_eq!(repo.problems(cx).unwrap()[0], "2 in open files");
}

#[gpui::test]
fn no_problems_for_a_text_you_changed_since_clears_the_list(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.type_text("x", cx);
    repo.has_problems(NET, Some(1), json!([]), cx);
    assert_eq!(repo.status(cx).as_deref(), Some("1 problem"));
}

#[gpui::test]
fn a_checked_repo_lists_a_file_you_didnt_open_and_f8_opens_it(cx: &mut TestAppContext) {
    let repo = in_a_checked_repo(cx);
    repo.press("shift-cmd-m", cx);
    let shown = ["1 in the repo", "src/jobs.rs 1", "> 2 stop is wrong E0308"];
    assert_eq!(repo.problems(cx).unwrap(), shown);
    repo.press("f8", cx);
    repo.is_at("Problem 1 of 1", JOBS_TEXT, (1, 3), cx);
    assert_eq!(repo.underlined(cx), 1);
    repo.close_the_file(JOBS, cx);
    repo.click(RUST_FILE, cx);
    assert_eq!(repo.status(cx).as_deref(), Some("1 problem"));
}

#[gpui::test]
fn only_a_file_in_the_sessions_folders_shows(cx: &mut TestAppContext) {
    let repo = in_a_checked_repo(cx);
    let elsewhere = json!({
        "path": "/work/other/src/main.rs",
        "version": null,
        "problems": [problem(0, 0, "error", "This is elsewhere.", None)],
    });
    repo.found(elsewhere, cx);
    assert_eq!(repo.status(cx).as_deref(), Some("1 problem"));
}

#[gpui::test]
fn without_the_check_only_the_open_files_show(cx: &mut TestAppContext) {
    let repo = in_a_checked_repo(cx);
    repo.server_is(repo.rust_server("running"), cx);
    let note = "No problems · cargo check is off";
    assert_eq!(repo.status(cx).as_deref(), Some(note));
}

#[gpui::test]
fn a_new_takod_starts_with_no_problems_of_closed_files(cx: &mut TestAppContext) {
    let repo = in_a_checked_repo(cx);
    repo.harness.set_reachable(false);
    repo.harness.takod.close();
    cx.run_until_parked();
    repo.harness.set_reachable(true);
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(repo.status(cx).as_deref(), Some("No problems"));
}

#[gpui::test]
fn each_state_says_why_there_are_none(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.press("shift-cmd-m", cx);
    let from_the_server = "Problems come from the language server.";
    let checks = changed(repo.rust_server("running"), "repo_code", true);
    let states = [
        (
            repo.rust_server("running"),
            "No problems in open files",
            "cargo check is off for this repo, so most Rust errors don't show.",
            "Change",
        ),
        (
            checks,
            "No problems in the repo",
            "cargo check runs on each save.",
            "",
        ),
        (
            repo.rust_server("starting"),
            "rust-analyzer is reading the repo…",
            "Problems show here when it's done.",
            "",
        ),
        (
            repo.rust_server("ask"),
            "rust-analyzer is off until you choose",
            from_the_server,
            "Choose",
        ),
        (
            repo.rust_server("failed"),
            "rust-analyzer stopped",
            from_the_server,
            "Try again",
        ),
    ];
    for (server, title, detail, button) in states {
        repo.server_is(server, cx);
        assert_eq!(repo.why_none(cx), [title, detail, button]);
        assert!(repo.sees("places-message", cx), "{title}");
        assert_eq!(repo.sees("problems-button", cx), !button.is_empty());
    }
    repo.click("problems-button", cx);
    assert_eq!(repo.sent(method::LANGUAGE_SERVER_START).len(), 1);
}

#[gpui::test]
fn typescript_says_that_it_checks_only_open_files(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.press("shift-cmd-m", cx);
    let why = [
        "No problems in open files",
        "TypeScript checks only the files you have open.",
        "",
    ];
    assert_eq!(repo.why_none(cx), why);
}

#[gpui::test]
fn with_no_server_the_list_says_so_and_f8_does_nothing(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click(RUST_FILE, cx);
    let caret = repo.caret(cx);
    repo.press("f8 shift-f8", cx);
    assert_eq!(repo.caret(cx), caret);
    repo.press("shift-cmd-m", cx);
    assert_eq!(repo.why_none(cx)[0], "No language server is running");
    repo.type_text("still works ", cx);
    assert!(repo.sees("unsaved", cx));
}

#[gpui::test]
fn the_problems_and_a_list_of_places_replace_each_other(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.finds(PlaceKind::Uses, &[(NET, 0, 9), (NET, 2, 6)]);
    repo.press("shift-cmd-m", cx);
    repo.click_at("sleep(200)", cx);
    repo.press("shift-f12", cx);
    assert_eq!(
        (repo.sees(LIST, cx), repo.sees("place-list", cx)),
        (false, true)
    );
    repo.press("shift-cmd-m", cx);
    assert_eq!(
        (repo.sees(LIST, cx), repo.sees("place-list", cx)),
        (true, false)
    );
}

#[gpui::test]
fn the_problems_go_with_the_editor_and_with_their_session(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.press("shift-cmd-m down", cx);
    repo.click("session-web", cx);
    assert_eq!(repo.problems(cx), None);
    repo.click("session-api", cx);
    assert!(repo.problems(cx).unwrap()[3].starts_with("> 3"));
    let editor = repo.editor(cx);
    editor.update(cx, |editor, cx| editor.close(cx));
    assert_eq!(repo.problems(cx), None);
}

#[gpui::test]
fn the_menu_opens_the_list_and_steps(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    right_click_in_the_text(&repo, cx);
    repo.click("editor-problems", cx);
    assert!(repo.sees(LIST, cx));
    repo.press("f8", cx);
    right_click_in_the_text(&repo, cx);
    assert!(!repo.sees(CARD, cx));
    repo.press("escape", cx);
    repo.press("cmd-up", cx);
    right_click_in_the_text(&repo, cx);
    repo.click("editor-next-problem", cx);
    let after_next = repo.status(cx).unwrap();
    assert!(after_next.starts_with("Problem "), "{after_next}");
    right_click_in_the_text(&repo, cx);
    repo.click("editor-previous-problem", cx);
    assert!(repo.status(cx).unwrap().starts_with("Problem "));
}

#[gpui::test]
fn the_menu_covers_the_card(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    right_click_in_the_text(&repo, cx);
    repo.press("escape", cx);
    let (line, column) = repo.caret(cx);
    let here = problem(line, column, "error", "This is here.", None);
    repo.has_problems(NET, Some(1), json!([here]), cx);
    repo.press("f8", cx);
    assert!(repo.sees(CARD, cx));
    right_click_in_the_text(&repo, cx);
    assert!(repo.sees("editor-menu", cx));
    assert!(!repo.sees(CARD, cx));
    repo.press("escape", cx);
    assert!(repo.sees(CARD, cx));
}

#[gpui::test]
fn the_menu_rows_do_nothing_when_no_server_runs(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "ask", cx);
    right_click_in_the_text(&repo, cx);
    repo.click("editor-problems", cx);
    assert!(repo.sees("editor-menu", cx));
    assert!(!repo.sees(LIST, cx));
}

#[gpui::test]
fn the_palette_opens_the_list_and_steps(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    for (name, status) in [
        ("Next problem", "Problem 1 of 3"),
        ("Previous problem", "Problem 3 of 3"),
    ] {
        repo.type_in_the_palette(name, cx);
        repo.press("enter", cx);
        assert_eq!(repo.status(cx).as_deref(), Some(status));
    }
    repo.type_in_the_palette("problems list", cx);
    repo.press("enter", cx);
    assert!(repo.sees(LIST, cx));
    repo.server_is(repo.typescript_server("ask"), cx);
    repo.has_problems(NET, Some(1), json!([]), cx);
    repo.has_problems(TIME, Some(1), json!([]), cx);
    let why = repo.why_it_waits("Next problem", cx);
    assert_eq!(why.as_deref(), Some("No language server is running"));
}

#[gpui::test]
fn compare_shows_no_problems_and_f8_stays_out(cx: &mut TestAppContext) {
    let repo = with_problems_in_two_files(cx);
    repo.type_text("x", cx);
    fs::write(repo.file(NET), "theirs\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    repo.click("compare-texts", cx);
    let caret = repo.caret(cx);
    for name in ["Next problem", "Problems list"] {
        repo.type_in_the_palette(name, cx);
        repo.press("enter", cx);
    }
    assert!(repo.sees("compare", cx));
    assert_eq!((repo.caret(cx), repo.card(cx)), (caret, None));
    assert_eq!(repo.problems(cx), None);
}
