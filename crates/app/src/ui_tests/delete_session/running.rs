use gpui::Context;
use tako_protocol::arm::ArmId;
use tako_protocol::ask::ErrorAskResult;
use tako_protocol::attach::ArmBusyData;
use tako_protocol::worktree::GitFailedData;

use super::*;
use crate::delete_session::failure::{Failure, Shown};
use crate::labels;
use crate::workspace::Workspace;

fn api() -> SessionId {
    SessionId("api".to_string())
}

fn git_fails(takod: &FakeTakod) {
    let failed = GitFailedData {
        command: Some("git worktree remove --force /worktrees/api".to_string()),
        exit: Some(255),
        output: "error: failed to delete: Directory not empty".to_string(),
        repo: Some(RepoId("github.com/acme/api".to_string())),
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::git_failed(failed));
}

fn an_arm_works(takod: &FakeTakod) {
    let busy = ArmBusyData {
        arm: ArmId("codex-1".to_string()),
        attached: false,
    };
    takod.fail_with(method::SESSION_DELETE, RpcError::arm_busy(busy));
}

impl Harness {
    fn change(
        &self,
        cx: &mut TestAppContext,
        change: impl FnOnce(&mut Workspace, &mut gpui::Window, &mut Context<Workspace>),
    ) {
        self.window(cx).update(cx, change).unwrap();
    }

    fn confirm_and_dont_wait(&self, cx: &mut TestAppContext) {
        self.change(cx, |workspace, window, cx| {
            let deleting = workspace.deleting().clone();
            deleting.update(cx, |delete, cx| delete.confirm(window, cx));
        });
    }

    fn delete_and_dont_wait(&self, session: SessionId, cx: &mut TestAppContext) {
        self.change(cx, |workspace, window, cx| {
            workspace.delete_session(session, window, cx)
        });
    }

    fn failure(&self, cx: &mut TestAppContext) -> Option<Failure> {
        self.window(cx)
            .read_with(cx, |workspace, cx| {
                workspace.deleting().read(cx).failure().cloned()
            })
            .unwrap()
    }
}

fn asked_in_the_session(cx: &mut TestAppContext) -> Harness {
    let harness = start(cx);
    harness.click("session-api", cx);
    would_lose(&harness.takod, vec![changes(7, &["a.ts"], &[])], Vec::new());
    harness.delete_from_the_menu(cx);
    assert!(harness.question(cx).is_some());
    assert_eq!(harness.selection(cx), Selection::Session(api()));
    harness
}

fn failed_in_the_session(cx: &mut TestAppContext) -> Harness {
    let harness = asked_in_the_session(cx);
    git_fails(&harness.takod);
    harness.click("delete-session-confirm", cx);
    harness
}

fn failed_in_another_session(cx: &mut TestAppContext) -> Harness {
    let harness = asked_in_the_session(cx);
    git_fails(&harness.takod);
    harness.confirm_and_dont_wait(cx);
    harness.change(cx, |workspace, _, cx| {
        workspace.select(Selection::Session(SessionId("web".to_string())), cx)
    });
    cx.run_until_parked();
    harness
}

#[gpui::test]
fn a_running_delete_is_gray_and_leaves_the_session(cx: &mut TestAppContext) {
    let harness = asked_in_the_session(cx);
    deletes(&harness, json!([]));
    harness.confirm_and_dont_wait(cx);
    assert!(harness.is_on_screen("deleting-api", cx));
    assert_eq!(harness.selection(cx), Selection::Home);

    harness.change(cx, |workspace, window, cx| {
        workspace.select(Selection::Session(api()), cx);
        workspace.open_session_menu(api(), Point::default(), window, cx);
    });
    assert_eq!(harness.selection(cx), Selection::Home);
    assert!(!harness.is_on_screen("session-menu", cx));

    cx.run_until_parked();
    assert!(!harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn a_slow_check_turns_the_row_gray(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("session-api", cx);
    harness.change(cx, |workspace, _, cx| {
        let deleting = workspace.deleting().clone();
        deleting.update(cx, |delete, cx| delete.track(&api(), false, cx));
    });
    cx.run_until_parked();
    assert!(!harness.is_on_screen("deleting-api", cx));
    assert_eq!(harness.selection(cx), Selection::Session(api()));

    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(harness.is_on_screen("deleting-api", cx));
    assert_eq!(harness.selection(cx), Selection::Home);
}

#[gpui::test]
fn a_question_after_a_slow_check_brings_the_session_back(cx: &mut TestAppContext) {
    let harness = start(cx);
    harness.click("session-api", cx);
    would_lose(&harness.takod, vec![changes(7, &["a.ts"], &[])], Vec::new());
    harness.delete_and_dont_wait(api(), cx);
    harness.change(cx, |workspace, _, cx| {
        let deleting = workspace.deleting().clone();
        deleting.update(cx, |delete, cx| delete.show_deleting(&api(), cx));
    });
    assert_eq!(harness.selection(cx), Selection::Home);

    cx.run_until_parked();
    assert!(harness.question(cx).is_some());
    assert!(!harness.is_on_screen("deleting-api", cx));
    assert_eq!(harness.selection(cx), Selection::Session(api()));
}

#[gpui::test]
fn a_failed_delete_says_why_and_try_again_sends_what_you_confirmed(cx: &mut TestAppContext) {
    let harness = failed_in_the_session(cx);
    assert!(harness.is_on_screen("delete-session-failed", cx));
    assert!(harness.is_on_screen("delete-failed-api", cx));
    assert_eq!(harness.selection(cx), Selection::Home);
    let failure = harness.failure(cx).unwrap();
    assert_eq!(
        failure.why,
        "git couldn't remove api's worktree, so the session stays."
    );

    deletes(&harness, json!([]));
    harness.click("delete-session-again", cx);
    let confirmed = sent(seen(7), json!([]));
    assert_eq!(harness.deletes_sent()[1..], [confirmed.clone(), confirmed]);
    assert!(!harness.is_on_screen("delete-session-failed", cx));
    assert!(!harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn try_again_asks_again_when_something_changed(cx: &mut TestAppContext) {
    let harness = failed_in_the_session(cx);
    would_lose(&harness.takod, vec![changes(8, &["b.ts"], &[])], Vec::new());
    harness.click("delete-session-again", cx);
    let question = harness.question(cx).expect("the app didn't ask again");
    assert_eq!(question.parts[0].rows[0].path, "b.ts");
}

#[gpui::test]
fn in_another_session_the_row_turns_red_and_a_click_opens_the_error(cx: &mut TestAppContext) {
    let harness = failed_in_another_session(cx);
    let web = Selection::Session(SessionId("web".to_string()));
    assert_eq!(harness.selection(cx), web);
    assert!(harness.is_on_screen("delete-failed-api", cx));
    assert!(!harness.is_on_screen("delete-session-failed", cx));

    harness.click("session-api", cx);
    assert!(harness.is_on_screen("delete-session-failed", cx));
    assert_eq!(harness.selection(cx), web);
    harness.click("delete-session-close", cx);
    assert!(!harness.is_on_screen("delete-session-failed", cx));
    assert!(!harness.is_on_screen("delete-failed-api", cx));
    harness.click("session-api", cx);
    assert_eq!(harness.selection(cx), Selection::Session(api()));
}

#[gpui::test]
fn escape_closes_the_error(cx: &mut TestAppContext) {
    let harness = failed_in_the_session(cx);
    harness.command_k(cx);
    assert!(!harness.is_on_screen("palette-overlay", cx));
    harness.escape(cx);
    assert_eq!(harness.failure(cx), None);
    assert!(!harness.is_on_screen("delete-failed-api", cx));
    assert!(harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn the_menu_of_a_red_row_starts_from_nothing_confirmed(cx: &mut TestAppContext) {
    let harness = failed_in_another_session(cx);
    would_lose(&harness.takod, vec![changes(7, &["a.ts"], &[])], Vec::new());
    harness.delete_from_the_menu(cx);
    assert_eq!(harness.deletes_sent()[2], sent(json!([]), json!([])));
    assert!(harness.question(cx).is_some());
    assert!(!harness.is_on_screen("delete-failed-api", cx));
}

#[gpui::test]
fn an_arm_that_started_to_work_keeps_the_session_on_screen(cx: &mut TestAppContext) {
    let harness = asked_in_the_session(cx);
    an_arm_works(&harness.takod);
    harness.click("delete-session-confirm", cx);
    assert!(harness.is_on_screen("delete-session-failed", cx));
    assert_eq!(harness.selection(cx), Selection::Session(api()));
    let failure = harness.failure(cx).unwrap();
    assert_eq!(
        failure.why,
        "codex-1 started to work, so the session stays. Nothing is deleted."
    );
    let Shown::Arms(arms) = failure.shown else {
        panic!("the error doesn't list the arm");
    };
    assert_eq!(arms[0].badge, API_FOLDER);

    deletes(&harness, json!([]));
    harness.click("delete-session-again", cx);
    assert!(!harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn ask_an_agent_sends_the_error_and_closes_it(cx: &mut TestAppContext) {
    let harness = failed_in_the_session(cx);
    let asked = ErrorAskResult {
        session: SessionId("api-2".to_string()),
        shown: true,
        removed: 0,
    };
    harness.takod.set_reply(method::ERROR_ASK, asked);
    harness.click("delete-session-ask", cx);
    let asks = harness.takod.sent(method::ERROR_ASK);
    assert_eq!(
        asks[0]["source"],
        json!({"kind": "delete", "session": "api", "repo": "github.com/acme/api"})
    );
    assert_eq!(
        asks[0]["shown"]["output"],
        "git worktree remove\nerror: failed to delete: Directory not empty"
    );
    assert!(!harness.is_on_screen("delete-session-failed", cx));
    assert!(harness.is_on_screen("delete-failed-api", cx));
}

#[gpui::test]
fn an_ask_that_fails_says_so_in_the_error(cx: &mut TestAppContext) {
    let harness = failed_in_the_session(cx);
    harness.takod.fail_with(
        method::ERROR_ASK,
        RpcError::new(code::INTERNAL_ERROR, labels::ERROR_GONE),
    );
    harness.click("delete-session-ask", cx);
    assert!(harness.is_on_screen("delete-session-failed", cx));
    assert!(harness.is_on_screen("delete-session-ask-error", cx));
}

#[gpui::test]
fn a_session_that_is_gone_already_counts_as_deleted(cx: &mut TestAppContext) {
    let harness = asked_in_the_session(cx);
    harness.takod.set_sessions(vec![session("web", WEB_FOLDER)]);
    harness.takod.fail_with(
        method::SESSION_DELETE,
        RpcError::not_found("session", "api"),
    );
    harness.click("delete-session-confirm", cx);
    assert!(!harness.is_on_screen("delete-session-failed", cx));
    assert!(!harness.is_on_screen("session-api", cx));
}

#[gpui::test]
fn the_error_goes_with_its_session(cx: &mut TestAppContext) {
    let harness = failed_in_the_session(cx);
    harness.takod.set_sessions(vec![session("web", WEB_FOLDER)]);
    cx.update(|cx| {
        crate::shell::connection(cx).update(cx, |connection, cx| connection.refresh(cx))
    })
    .detach();
    cx.run_until_parked();
    assert_eq!(harness.failure(cx), None);
    assert!(!harness.is_on_screen("delete-session-failed", cx));
}

#[gpui::test]
fn two_deletes_ask_one_after_the_other(cx: &mut TestAppContext) {
    let harness = start(cx);
    would_lose(&harness.takod, vec![changes(7, &["a.ts"], &[])], Vec::new());
    harness.delete_and_dont_wait(api(), cx);
    harness.delete_and_dont_wait(SessionId("web".to_string()), cx);
    cx.run_until_parked();
    assert_eq!(harness.deletes_sent().len(), 2);
    harness.click("delete-session-keep", cx);
    assert!(harness.is_on_screen("delete-session-question", cx));
    harness.click("delete-session-keep", cx);
    assert!(!harness.is_on_screen("delete-session-question", cx));
}
