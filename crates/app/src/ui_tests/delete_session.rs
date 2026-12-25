mod running;
mod scratch;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};
use gpui::{Pixels, Point, VisualTestContext};
use serde_json::{Value, json};
use tako_protocol::session::{
    GoneRepo, SubmoduleCommits, UncommittedChangesData, UncommittedWorktree,
};
use tako_protocol::storage::RepoId;
use tako_protocol::terminal::{Terminal, TerminalsRunningData};
use tako_protocol::types::{SessionId, SessionState, TerminalId};
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::{API_FOLDER, Harness, WEB_FOLDER, buttons, session, type_in_composer};
use crate::delete_session::question::Question;
use crate::link_state::LinkState;
use crate::workspace::Selection;

const API_WORKTREE: &str = "/Users/example/.tako/worktrees/github.com/acme/api/api/codex-1";

fn info(state: &str, in_turn: bool) -> Value {
    json!({
        "session": "api",
        "folders": [API_FOLDER],
        "repos": [
            {"repo": "github.com/acme/api", "folder": API_FOLDER},
            {"repo": "github.com/acme/web", "folder": WEB_FOLDER},
        ],
        "mode": "ask",
        "model": null,
        "arms": [{
            "arm": "codex-1",
            "agent": "codex",
            "repo": "github.com/acme/api",
            "worktree": API_WORKTREE,
            "branch": "tako/api/codex-1",
            "state": state,
            "mode": null,
            "model": null,
            "paused": null,
            "in_turn": in_turn,
        }],
    })
}

fn start(cx: &mut TestAppContext) -> Harness {
    let takod = FakeTakod::new();
    takod.set_sessions(vec![session("api", API_FOLDER), session("web", WEB_FOLDER)]);
    takod.set_reply(method::SESSION_GET, info("running", false));
    Harness::start_with(cx, takod, true)
}

fn changes(revision: u64, files: &[&str], ignored: &[&str]) -> UncommittedWorktree {
    let owned = |paths: &[&str]| paths.iter().map(|path| path.to_string()).collect();
    UncommittedWorktree {
        worktree: PathBuf::from(API_WORKTREE),
        repo: RepoId("github.com/acme/api".to_string()),
        revision,
        files: owned(files),
        more_files: 0,
        added: 6,
        removed: 1,
        ignored: owned(ignored),
        more_ignored: 0,
        submodules: Vec::new(),
    }
}

fn gone(name: &str, folder: &str) -> GoneRepo {
    GoneRepo {
        repo: RepoId(format!("github.com/acme/{name}")),
        folder: PathBuf::from(folder),
    }
}

fn would_lose(takod: &Arc<FakeTakod>, worktrees: Vec<UncommittedWorktree>, gone: Vec<GoneRepo>) {
    let lost = UncommittedChangesData {
        worktrees,
        gone,
        scratch: None,
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::uncommitted_changes(lost));
}

fn still_run(takod: &Arc<FakeTakod>, terminals: &[&str], changes_committed: bool) {
    let terminals = terminals.iter().map(|id| Terminal {
        terminal: TerminalId(id.to_string()),
        session: SessionId("api".to_string()),
        folder: PathBuf::from(API_WORKTREE),
        arm: None,
        title: format!("run {id}"),
        program: None,
        exit: None,
    });
    let running = TerminalsRunningData {
        terminals: terminals.collect(),
        changes_committed,
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::terminals_running(running));
}

fn deletes(harness: &Harness, kept: Value) {
    harness
        .takod
        .set_reply(method::SESSION_DELETE, json!({"kept_branches": kept}));
    harness.takod.set_sessions(vec![session("web", WEB_FOLDER)]);
}

impl Harness {
    fn middle_of(&self, selector: &'static str, cx: &mut TestAppContext) -> Point<Pixels> {
        VisualTestContext::from_window(self.window(cx).into(), cx)
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("nothing on screen is named {selector}"))
            .center()
    }

    pub(super) fn right_click(&self, selector: &'static str, cx: &mut TestAppContext) {
        let position = self.middle_of(selector, cx);
        let mut window = VisualTestContext::from_window(self.window(cx).into(), cx);
        window.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
        window.simulate_mouse_up(position, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
    }

    fn second_click_of_a_double_click(&self, selector: &'static str, cx: &mut TestAppContext) {
        let position = self.middle_of(selector, cx);
        let mut window = VisualTestContext::from_window(self.window(cx).into(), cx);
        window.simulate_event(MouseDownEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 2,
            first_mouse: false,
        });
        window.simulate_event(MouseUpEvent {
            position,
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 2,
        });
        cx.run_until_parked();
    }

    fn delete_from_the_menu(&self, cx: &mut TestAppContext) {
        self.right_click("session-api", cx);
        self.click("delete-session", cx);
    }

    fn question(&self, cx: &mut TestAppContext) -> Option<Question> {
        self.window(cx)
            .read_with(cx, |workspace, cx| {
                workspace.deleting().read(cx).question().cloned()
            })
            .unwrap()
    }

    fn deletes_sent(&self) -> Vec<Value> {
        self.takod.sent(method::SESSION_DELETE)
    }

    fn escape(&self, cx: &mut TestAppContext) {
        self.press_keys("escape", cx);
    }

    fn command_k(&self, cx: &mut TestAppContext) {
        self.press_keys("cmd-k", cx);
    }

    pub(super) fn press_keys(&self, keys: &str, cx: &mut TestAppContext) {
        let window = self.window(cx);
        cx.simulate_keystrokes(window.into(), keys);
        cx.run_until_parked();
    }
}

fn sent(discard: Value, delete_anyway: Value) -> Value {
    json!({"session": "api", "discard": discard, "delete_anyway": delete_anyway, "end_terminals": []})
}

fn sent_with_terminals(discard: Value, end_terminals: Value) -> Value {
    json!({"session": "api", "discard": discard, "delete_anyway": [], "end_terminals": end_terminals})
}

fn seen(revision: u64) -> Value {
    json!([{"worktree": API_WORKTREE, "revision": revision}])
}

#[gpui::test]
fn a_right_click_opens_the_menu_and_keeps_the_selection(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.right_click("session-api", cx);
    assert!(harness.is_on_screen("session-menu", cx));
    assert!(harness.is_on_screen("delete-session", cx));
    assert_eq!(harness.selection(cx), Selection::Home);

    harness.escape(cx);
    assert!(!harness.is_on_screen("session-menu", cx));
    harness.right_click("session-api", cx);
    harness.click("main-area", cx);
    assert!(!harness.is_on_screen("session-menu", cx));
    assert!(harness.deletes_sent().is_empty());
}

#[gpui::test]
fn the_row_is_gray_while_an_arm_works_or_is_attached(cx: &mut TestAppContext) {
    let harness = start(cx);
    for (state, in_turn) in [("running", true), ("attached", false)] {
        harness
            .takod
            .set_reply(method::SESSION_GET, info(state, in_turn));
        harness.right_click("session-api", cx);
        assert!(!harness.is_on_screen("delete-session", cx), "{state}");
        harness.click("delete-session-busy", cx);
        assert!(harness.is_on_screen("session-menu", cx));
        harness.escape(cx);
    }
    assert!(harness.deletes_sent().is_empty());
}

#[gpui::test]
fn the_row_follows_the_arm_while_the_menu_is_open(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.right_click("session-api", cx);
    harness
        .takod
        .notify_app(method::ARM_TURN_STARTED, Some(json!({"arm": "codex-1"})));
    cx.run_until_parked();
    assert!(harness.is_on_screen("delete-session-busy", cx));
}

#[gpui::test]
fn a_running_session_that_isnt_loaded_yet_is_gray(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    let mut running = session("api", API_FOLDER);
    running.state = SessionState::Running;
    takod.set_sessions(vec![running]);
    takod.fail_with(
        method::SESSION_GET,
        RpcError::new(code::INTERNAL_ERROR, "Not yet."),
    );
    let harness = Harness::start_with(cx, takod, true);
    harness.right_click("session-api", cx);
    assert!(harness.is_on_screen("delete-session-busy", cx));
}

#[gpui::test]
fn a_session_with_nothing_to_lose_goes_with_no_question_and_no_notice(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("session-api", cx);
    deletes(&harness, json!([]));
    harness.delete_from_the_menu(cx);
    assert_eq!(harness.deletes_sent(), [sent(json!([]), json!([]))]);
    assert!(!harness.is_on_screen("delete-session-question", cx));
    assert!(!harness.is_on_screen("kept-branch-notice", cx));
    assert!(!harness.is_on_screen("session-api", cx));
    assert!(harness.is_on_screen("session-web", cx));
    assert_eq!(harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn deleting_another_session_keeps_yours_on_screen(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("session-web", cx);
    deletes(&harness, json!([]));
    harness.delete_from_the_menu(cx);
    let web = Selection::Session(SessionId("web".to_string()));
    assert_eq!(harness.selection(cx), web);
}

#[gpui::test]
fn tab_stays_inside_the_question_and_enter_presses_its_buttons(cx: &mut TestAppContext) {
    let harness = start(cx);
    would_lose(&harness.takod, vec![changes(7, &["a.ts"], &[])], Vec::new());
    harness.delete_from_the_menu(cx);
    let asked = harness.calls_to(method::SESSION_DELETE);
    buttons::press(&harness, "tab tab tab tab enter", cx);
    assert!(!harness.is_on_screen("delete-session-question", cx));
    assert_eq!(harness.calls_to(method::SESSION_DELETE), asked);

    harness.delete_from_the_menu(cx);
    buttons::press(&harness, "tab enter", cx);
    assert_eq!(harness.calls_to(method::SESSION_DELETE), asked + 2);
}

#[gpui::test]
fn keep_session_and_escape_delete_nothing(cx: &mut TestAppContext) {
    let harness = start(cx);
    would_lose(&harness.takod, vec![changes(7, &["a.ts"], &[])], Vec::new());
    harness.delete_from_the_menu(cx);
    assert!(harness.is_on_screen("delete-session-question", cx));
    harness.click("delete-session-keep", cx);
    assert!(!harness.is_on_screen("delete-session-question", cx));

    harness.delete_from_the_menu(cx);
    assert!(harness.is_on_screen("delete-session-question", cx));
    harness.escape(cx);
    assert!(!harness.is_on_screen("delete-session-question", cx));

    let nothing = sent(json!([]), json!([]));
    assert_eq!(harness.deletes_sent(), [nothing.clone(), nothing]);
    assert!(harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn a_change_between_the_question_and_the_confirm_asks_again(cx: &mut TestAppContext) {
    let harness = start(cx);
    would_lose(&harness.takod, vec![changes(7, &["a.ts"], &[])], Vec::new());
    harness.delete_from_the_menu(cx);
    would_lose(
        &harness.takod,
        vec![changes(8, &["a.ts", "b.ts"], &[])],
        Vec::new(),
    );
    harness.click("delete-session-confirm", cx);
    let again = harness.question(cx).expect("the app didn't ask again");
    assert_eq!(
        again.parts[0].why,
        "2 files aren't committed. You lose their changes."
    );
    assert!(harness.is_on_screen("session-api", cx));

    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    assert_eq!(
        harness.deletes_sent(),
        [
            sent(json!([]), json!([])),
            sent(seen(7), json!([])),
            sent(seen(8), json!([])),
        ]
    );
    assert!(!harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn only_ignored_files_ask_too_and_confirm_the_revision(cx: &mut TestAppContext) {
    let harness = start(cx);
    would_lose(&harness.takod, vec![changes(7, &[], &[".env"])], Vec::new());
    harness.delete_from_the_menu(cx);
    let question = harness.question(cx).expect("the app didn't ask");
    assert_eq!(question.confirm, "Delete and lose files");
    assert_eq!(question.parts[0].rows[0].path, ".env");
    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    assert_eq!(harness.deletes_sent()[1], sent(seen(7), json!([])));
}

#[gpui::test]
fn running_shells_ask_and_confirm_their_ids(cx: &mut TestAppContext) {
    let harness = start(cx);
    still_run(&harness.takod, &["t1", "t2"], true);
    harness.delete_from_the_menu(cx);
    let question = harness.question(cx).expect("the app didn't ask");
    assert_eq!(question.confirm, "Stop them and delete");
    assert_eq!(question.parts[0].rows[0].path, "run t1");
    assert_eq!(question.parts[0].rows[0].badge, API_FOLDER);
    harness.click("delete-session-keep", cx);
    assert_eq!(harness.deletes_sent().len(), 1);
    assert!(harness.is_on_screen("session-api", cx));

    harness.delete_from_the_menu(cx);
    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    assert_eq!(
        harness.deletes_sent()[2],
        sent_with_terminals(json!([]), json!(["t1", "t2"]))
    );
    assert!(!harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn shells_and_files_ask_one_after_the_other(cx: &mut TestAppContext) {
    let harness = start(cx);
    still_run(&harness.takod, &["t1"], false);
    harness.delete_from_the_menu(cx);
    let first = harness.question(cx).expect("the app didn't ask");
    assert_eq!(first.confirm, "Stop it and delete");
    assert_eq!(first.detail, "Your own repo folders stay as they are.");

    would_lose(&harness.takod, vec![changes(7, &["a.ts"], &[])], Vec::new());
    harness.click("delete-session-confirm", cx);
    let second = harness
        .question(cx)
        .expect("the app didn't ask about files");
    assert_eq!(second.confirm, "Delete and lose changes");

    still_run(&harness.takod, &["t1", "t2"], false);
    harness.click("delete-session-confirm", cx);
    let third = harness.question(cx).expect("the app didn't ask again");
    assert_eq!(third.confirm, "Stop them and delete");

    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    assert_eq!(
        harness.deletes_sent(),
        [
            sent_with_terminals(json!([]), json!([])),
            sent_with_terminals(json!([]), json!(["t1"])),
            sent_with_terminals(seen(7), json!(["t1"])),
            sent_with_terminals(seen(7), json!(["t1", "t2"])),
        ]
    );
}

#[gpui::test]
fn a_new_takod_gets_no_old_terminal_ids(cx: &mut TestAppContext) {
    let harness = start(cx);
    still_run(&harness.takod, &["t1"], true);
    harness.delete_from_the_menu(cx);
    harness.takod.close();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert_eq!(harness.state(cx), LinkState::Connected);
    harness.click("delete-session-confirm", cx);
    assert_eq!(
        harness.deletes_sent()[1],
        sent_with_terminals(json!([]), json!([]))
    );
}

#[gpui::test]
fn commits_in_a_submodule_ask_and_confirm_the_revision(cx: &mut TestAppContext) {
    let harness = start(cx);
    let commits = |revision, commits| UncommittedWorktree {
        submodules: vec![SubmoduleCommits {
            path: "vendor/proto".to_string(),
            commits,
        }],
        ..changes(revision, &[], &[])
    };
    would_lose(&harness.takod, vec![commits(7, 2)], Vec::new());
    harness.delete_from_the_menu(cx);
    let question = harness.question(cx).expect("the app didn't ask");
    assert_eq!(question.confirm, "Delete and lose commits");
    would_lose(&harness.takod, vec![commits(8, 3)], Vec::new());
    harness.click("delete-session-confirm", cx);
    let again = harness.question(cx).expect("the app didn't ask again");
    assert!(again.parts[0].why.starts_with("3 commits in submodules"));
    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    let sent_at = |index: usize| harness.deletes_sent()[index].clone();
    assert_eq!(sent_at(1), sent(seen(7), json!([])));
    assert_eq!(sent_at(2), sent(seen(8), json!([])));
}

fn ask_about_both(cx: &mut TestAppContext) -> Harness {
    let harness = start(cx);
    would_lose(
        &harness.takod,
        vec![changes(7, &["a.ts"], &[])],
        vec![gone("web", WEB_FOLDER)],
    );
    harness.delete_from_the_menu(cx);
    let question = harness.question(cx).expect("the app didn't ask");
    assert_eq!(question.parts.len(), 2);
    assert_eq!(question.confirm, "Delete anyway");
    harness
}

#[gpui::test]
fn one_confirm_answers_a_gone_repo_and_changes(cx: &mut TestAppContext) {
    let harness = ask_about_both(cx);
    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    assert_eq!(
        harness.deletes_sent()[1..],
        [sent(seen(7), json!([WEB_FOLDER]))]
    );
    assert!(!harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn one_confirm_answers_a_gone_repo_and_ignored_files(cx: &mut TestAppContext) {
    let harness = start(cx);
    would_lose(
        &harness.takod,
        vec![changes(7, &[], &[".env"])],
        vec![gone("web", WEB_FOLDER)],
    );
    harness.delete_from_the_menu(cx);
    let question = harness.question(cx).expect("the app didn't ask");
    assert_eq!(question.parts.len(), 2);
    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    assert_eq!(
        harness.deletes_sent()[1..],
        [sent(seen(7), json!([WEB_FOLDER]))]
    );
}

#[gpui::test]
fn keeping_the_session_answers_neither(cx: &mut TestAppContext) {
    let harness = ask_about_both(cx);
    harness.click("delete-session-keep", cx);
    assert_eq!(harness.deletes_sent().len(), 1);
    assert_eq!(harness.question(cx), None);
    assert!(harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn a_folder_that_comes_back_before_the_confirm_asks_about_its_files(cx: &mut TestAppContext) {
    let harness = ask_about_both(cx);
    let mut web = changes(3, &["b.ts"], &[]);
    web.repo = RepoId("github.com/acme/web".to_string());
    web.worktree = PathBuf::from("/worktrees/web");
    let found = vec![changes(7, &["a.ts"], &[]), web];
    would_lose(&harness.takod, found, Vec::new());
    harness.click("delete-session-confirm", cx);
    let again = harness.question(cx).expect("the app didn't ask again");
    assert_eq!(again.parts.len(), 1);
    assert_eq!(again.parts[0].rows.len(), 2);
    assert_eq!(again.confirm, "Delete and lose changes");

    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    let both = json!([
        {"worktree": API_WORKTREE, "revision": 7},
        {"worktree": "/worktrees/web", "revision": 3},
    ]);
    assert_eq!(harness.deletes_sent()[2], sent(both, json!([])));
}

#[gpui::test]
fn a_file_that_changes_before_the_confirm_asks_about_both_again(cx: &mut TestAppContext) {
    let harness = ask_about_both(cx);
    would_lose(
        &harness.takod,
        vec![changes(8, &["a.ts", "b.ts"], &[])],
        vec![gone("web", WEB_FOLDER)],
    );
    harness.click("delete-session-confirm", cx);
    let again = harness.question(cx).expect("the app didn't ask again");
    assert_eq!(again.parts.len(), 2);
    assert!(again.parts[1].why.starts_with("2 files in the other repos"));
    assert!(harness.is_on_screen("session-api", cx));
    deletes(&harness, json!([]));
    harness.click("delete-session-confirm", cx);
    assert_eq!(
        harness.deletes_sent()[2],
        sent(seen(8), json!([WEB_FOLDER]))
    );
}

#[gpui::test]
fn a_double_click_doesnt_answer_the_next_question(cx: &mut TestAppContext) {
    let harness = start(cx);
    would_lose(
        &harness.takod,
        Vec::new(),
        vec![gone("web", WEB_FOLDER), gone("infra", "/code/infra")],
    );
    harness.delete_from_the_menu(cx);
    harness.click("delete-session-confirm", cx);
    harness.second_click_of_a_double_click("delete-session-confirm", cx);
    let second = harness.question(cx).expect("the second question is gone");
    assert!(second.parts[0].why.starts_with("infra's folder is gone"));
    assert_eq!(harness.deletes_sent().len(), 1);
}

#[gpui::test]
fn the_notice_names_a_kept_branch_until_you_close_it(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("session-api", cx);
    let kept = json!([{
        "repo": "github.com/acme/api",
        "branch": "tako/api/codex-1",
        "commits": 3,
    }]);
    deletes(&harness, kept);
    harness.delete_from_the_menu(cx);
    assert_eq!(harness.selection(cx), Selection::Home);
    assert!(harness.is_on_screen("kept-branch-notice", cx));
    let line = harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.deleting().read(cx).kept()[0].clone()
        })
        .unwrap();
    assert_eq!(line.before, "Deleted “api”. Kept the branch");
    assert_eq!(line.branch, "tako/api/codex-1");
    assert_eq!(line.after, "in api: 3 commits aren't merged.");

    harness.click("session-web", cx);
    assert!(harness.is_on_screen("kept-branch-notice", cx));
    harness.click("kept-branch-close", cx);
    assert!(!harness.is_on_screen("kept-branch-notice", cx));
}

#[gpui::test]
fn the_palette_closes_the_menu(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.right_click("session-api", cx);
    harness.command_k(cx);
    assert!(!harness.is_on_screen("session-menu", cx));
    assert!(harness.is_on_screen("palette-overlay", cx));
}

#[gpui::test]
fn the_palette_stays_closed_behind_a_question(cx: &mut TestAppContext) {
    let harness = ask_about_both(cx);
    harness.command_k(cx);
    assert!(!harness.is_on_screen("palette-overlay", cx));
    harness.escape(cx);
    assert_eq!(harness.question(cx), None);
    harness.command_k(cx);
    assert!(harness.is_on_screen("palette-overlay", cx));
}

#[gpui::test]
fn a_new_session_with_the_same_name_gets_no_old_text(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("session-api", cx);
    type_in_composer(&harness, "Old text", cx);
    deletes(&harness, json!([]));
    harness.delete_from_the_menu(cx);
    harness.takod.set_sessions(vec![session("api", API_FOLDER)]);
    cx.update(|cx| {
        crate::shell::connection(cx).update(cx, |connection, cx| connection.refresh(cx))
    })
    .detach();
    cx.run_until_parked();
    harness.click("session-api", cx);
    let text = harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap();
    assert_eq!(text, "");
}

fn search_delete_session(harness: &Harness, cx: &mut TestAppContext) {
    harness.press_keys("cmd-k", cx);
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "delete session");
    cx.run_until_parked();
}

#[gpui::test]
fn the_palette_deletes_the_session_on_screen(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("session-api", cx);
    deletes(&harness, json!([]));
    search_delete_session(&harness, cx);
    harness.press_keys("enter", cx);
    assert_eq!(harness.deletes_sent(), [sent(json!([]), json!([]))]);
    assert!(!harness.is_on_screen("command-palette", cx));
    assert!(!harness.is_on_screen("session-api", cx));
    assert_eq!(harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn the_palette_asks_before_it_loses_changes_and_gives_the_focus_back(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("session-api", cx);
    type_in_composer(&harness, "Add re", cx);
    would_lose(
        &harness.takod,
        vec![changes(1, &["src/client.ts"], &[])],
        vec![],
    );
    search_delete_session(&harness, cx);
    harness.press_keys("enter", cx);
    assert!(harness.question(cx).is_some());
    harness.escape(cx);
    assert!(harness.question(cx).is_none());
    let window = harness.window(cx);
    cx.simulate_input(window.into(), "try");
    cx.run_until_parked();
    let text = window
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).composer_text(cx)
        })
        .unwrap();
    assert_eq!(text, "Add retry");
}

#[gpui::test]
fn with_no_session_on_screen_delete_session_is_gray(cx: &mut TestAppContext) {
    let harness = start(cx);
    search_delete_session(&harness, cx);
    assert!(harness.is_on_screen("palette-action-Delete session", cx));
    assert_eq!(selected_in_the_palette(&harness, cx), None);
    harness.press_keys("enter", cx);
    assert!(harness.is_on_screen("command-palette", cx));
}

#[gpui::test]
fn enter_does_nothing_when_only_the_gray_row_has_your_words(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness
        .takod
        .set_reply(method::SESSION_GET, info("running", true));
    harness.click("session-api", cx);
    let opened = harness.takod.sent(method::SESSION_OPEN).len();
    search_delete_session(&harness, cx);
    assert_eq!(selected_in_the_palette(&harness, cx), None);
    harness.press_keys("enter", cx);
    assert!(harness.is_on_screen("command-palette", cx));
    assert!(harness.deletes_sent().is_empty());
    assert_eq!(harness.takod.sent(method::SESSION_OPEN).len(), opened);

    harness.press_keys("up", cx);
    let last = selected_in_the_palette(&harness, cx);
    assert_eq!(last.as_deref(), Some("New session: “delete session”"));
    harness.press_keys("enter", cx);
    assert_eq!(harness.takod.sent(method::SESSION_OPEN).len(), opened + 1);
}

fn selected_in_the_palette(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let palette = workspace.palette().unwrap().read(cx);
            palette.selected_row().map(|row| row.title.clone())
        })
        .unwrap()
}

#[gpui::test]
fn the_palette_row_is_gray_while_an_arm_works_or_is_attached(cx: &mut TestAppContext) {
    for (state, in_turn) in [("running", true), ("attached", false)] {
        let harness = start(cx);
        harness
            .takod
            .set_reply(method::SESSION_GET, info(state, in_turn));
        harness.click("session-api", cx);
        search_delete_session(&harness, cx);
        let detail = harness
            .window(cx)
            .read_with(cx, |workspace, cx| {
                let palette = workspace.palette().unwrap().read(cx);
                let rows = palette.groups().iter().flat_map(|group| &group.rows);
                rows.filter(|row| row.waits)
                    .find_map(|row| row.detail.clone())
            })
            .unwrap();
        assert_eq!(detail.as_deref(), Some("Stop its arms first"), "{state}");
        harness.click("palette-action-Delete session", cx);
        assert!(harness.is_on_screen("command-palette", cx), "{state}");
        assert!(harness.deletes_sent().is_empty(), "{state}");
        harness.press_keys("escape escape", cx);
    }
}
