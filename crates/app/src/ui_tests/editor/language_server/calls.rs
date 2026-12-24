use gpui::MouseButton;
use tako_protocol::code;
use tako_protocol::language_server::{CallDirection, CallId, FunctionCall, TextSpan};
use tako_testkit::THE_ASKED_FUNCTION;

use super::*;

const CALLS: &str = method::LANGUAGE_SERVER_CALLS;
const START: CallId = CallId(1);
const SAVE: CallId = CallId(2);
const MAIN: CallId = CallId(3);
const NOT_A_FUNCTION: &str = "sleep isn't a function\nFind uses (⇧F12) shows where it's used.";

impl Repo {
    fn call(&self, id: CallId, name: &str, (path, line, column): (&str, u32, u32)) -> FunctionCall {
        let place = |column| TextPlace { line, column };
        FunctionCall {
            id,
            name: name.to_string(),
            path: self.file(path),
            at: TextSpan {
                start: place(column),
                end: place(column + name.len() as u32),
            },
        }
    }

    fn knows_callers(&self) {
        let takod = &self.harness.takod;
        let first = [
            self.call(START, "startSync", (TIME, 1, 26)),
            self.call(SAVE, "saveNow", (NET, 2, 6)),
        ];
        let deeper = [self.call(MAIN, "main", (NET, 0, 9))];
        takod.set_calls(None, CallDirection::Callers, first.to_vec());
        takod.set_calls(Some(START), CallDirection::Callers, deeper.to_vec());
    }

    fn open_calls(&self, cx: &mut TestAppContext) {
        let place = self.place_of("sleep(200)", cx);
        let (button, plain) = (MouseButton::Right, Modifiers::default());
        self.mouse(cx, |window| {
            window.simulate_mouse_down(place, button, plain);
            window.simulate_mouse_up(place, button, plain);
        });
        self.click("editor-calls", cx);
    }

    fn calls(&self, cx: &mut TestAppContext) -> Option<Vec<String>> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.calls_text())
    }

    fn calls_fail(&self, state: &str) {
        let error = not_ready(&self.typescript_server(state));
        self.harness.takod.fail_with(CALLS, error);
    }
}

fn with_calls(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.knows_callers();
    repo.open_calls(cx);
    repo
}

#[gpui::test]
fn calls_shows_the_callers_and_a_level_loads_when_you_open_it(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    let closed = [
        "sleep callers, 2",
        ">+ startSync lib/time.ts:2",
        " + saveNow lib/net.ts:3",
    ];
    assert_eq!(repo.calls(cx).unwrap(), closed);
    assert_eq!(repo.sent(CALLS).len(), 1);
    assert_eq!(repo.sent(CALLS)[0]["direction"], "callers");
    repo.press("right", cx);
    let open = [
        "sleep callers, 2",
        ">v startSync lib/time.ts:2",
        "   + main lib/net.ts:1",
        " + saveNow lib/net.ts:3",
    ];
    assert_eq!(repo.calls(cx).unwrap(), open);
    assert_eq!(repo.sent(CALLS).len(), 2);
    assert_eq!(repo.sent(CALLS)[1]["of"], json!({"call": 1}));
    repo.press("left", cx);
    assert_eq!(repo.calls(cx).unwrap(), closed);
    repo.press("right", cx);
    assert_eq!(repo.calls(cx).unwrap(), open);
    assert_eq!(repo.sent(CALLS).len(), 2);
}

#[gpui::test]
fn the_keys_walk_the_levels_and_the_last_one_has_no_arrow(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    for _ in 0..3 {
        repo.press("right", cx);
    }
    let last = [
        "sleep callers, 2",
        " v startSync lib/time.ts:2",
        ">    main lib/net.ts:1",
        " + saveNow lib/net.ts:3",
    ];
    assert_eq!(repo.calls(cx).unwrap(), last);
    repo.press("down", cx);
    assert!(repo.calls(cx).unwrap()[3].starts_with('>'));
    repo.press("up left", cx);
    assert!(repo.calls(cx).unwrap()[1].starts_with('>'));
}

#[gpui::test]
fn enter_and_a_click_open_the_function_and_the_list_stays(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    repo.press("enter", cx);
    assert_eq!(repo.text(cx).as_deref(), Some(TIME_TEXT));
    assert_eq!(repo.caret(cx), (1, 25));
    repo.click("call-row-1", cx);
    assert_eq!(repo.text(cx).as_deref(), Some(NET_TEXT));
    assert_eq!(repo.caret(cx), (2, 6));
    assert!(repo.calls(cx).unwrap()[2].starts_with('>'));
    repo.press("escape", cx);
    assert_eq!(repo.calls(cx), None);
}

#[gpui::test]
fn the_arrow_opens_and_closes_a_level_and_opens_no_file(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    repo.click("call-chevron-0", cx);
    assert_eq!(repo.calls(cx).unwrap().len(), 4);
    repo.click("call-chevron-0", cx);
    assert_eq!(repo.calls(cx).unwrap().len(), 3);
    assert_eq!(repo.text(cx).as_deref(), Some(NET_TEXT));
}

#[gpui::test]
fn the_switch_shows_what_the_function_calls(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    let library = FunctionCall {
        path: PathBuf::from("/usr/lib/node_modules/typescript/lib/lib.es5.d.ts"),
        ..repo.call(SAVE, "splice", ("", 1300, 4))
    };
    let with_retry = repo.call(START, "with\u{202e}Retry", (TIME, 1, 26));
    let first = vec![library, with_retry];
    let takod = &repo.harness.takod;
    takod.set_calls(None, CallDirection::Callees, first);
    repo.press("enter", cx);
    repo.type_text("x", cx);
    repo.click("callees", cx);
    let shown = [
        "sleep callees, 2",
        ">+ with<U+202E>Retry lib/time.ts:2",
        "   splice lib.es5.d.ts:1301",
    ];
    assert_eq!(repo.calls(cx).unwrap(), shown);
    let asked = &repo.sent(CALLS)[1];
    assert_eq!(asked["direction"], "callees");
    assert_eq!(asked["of"], json!({"call": THE_ASKED_FUNCTION}));
    repo.click("callees", cx);
    assert_eq!(repo.sent(CALLS).len(), 2);
    repo.click("callers", cx);
    assert_eq!(repo.calls(cx).unwrap()[0], "sleep callers, 2");
}

#[gpui::test]
fn a_function_nothing_calls_says_so(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let takod = &repo.harness.takod;
    takod.set_calls(None, CallDirection::Callers, Vec::new());
    repo.open_calls(cx);
    assert_eq!(repo.calls(cx).unwrap(), ["sleep none"]);
    assert!(repo.sees("places-message", cx));
    repo.click("close-calls", cx);
    assert_eq!(repo.calls(cx), None);
}

#[gpui::test]
fn a_word_that_is_no_function_gets_a_card_and_no_list(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.open_calls(cx);
    assert_eq!(repo.calls(cx), None);
    assert_eq!(repo.reason(cx).as_deref(), Some(NOT_A_FUNCTION));
    repo.press("up", cx);
    assert_eq!(repo.reason(cx), None);
}

#[gpui::test]
fn the_list_waits_for_a_server_that_reads_the_repo(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "starting", cx);
    repo.calls_fail("starting");
    repo.knows_callers();
    repo.open_calls(cx);
    assert_eq!(repo.calls(cx).unwrap(), ["sleep waiting"]);
    assert!(repo.sees("places-message", cx));
    repo.harness.takod.answer_again(CALLS);
    repo.server_is(repo.typescript_server("running"), cx);
    assert_eq!(repo.calls(cx).unwrap()[0], "sleep callers, 2");
}

#[gpui::test]
fn a_level_says_that_it_loads_and_closing_it_ends_the_question(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    repo.server_is(repo.typescript_server("starting"), cx);
    repo.calls_fail("starting");
    repo.press("right", cx);
    let loading = [
        "sleep callers, 2",
        ">v startSync lib/time.ts:2",
        "     Finding callers…",
        " + saveNow lib/net.ts:3",
    ];
    assert_eq!(repo.calls(cx).unwrap(), loading);
    repo.press("left", cx);
    repo.harness.takod.answer_again(CALLS);
    repo.server_is(repo.typescript_server("running"), cx);
    assert_eq!(repo.calls(cx).unwrap().len(), 3);
    assert_eq!(repo.sent(CALLS).len(), 2);
}

#[gpui::test]
fn a_level_with_no_answer_can_be_opened_again(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    let row = |repo: &Repo, cx: &mut TestAppContext| repo.calls(cx).unwrap()[2].clone();
    repo.calls_fail("running");
    repo.press("right", cx);
    assert_eq!(row(&repo, cx), "     No answer. Open this level again.");
    let gone = RpcError::new(code::NOT_FOUND, "No call with ID 1.");
    repo.harness.takod.fail_with(CALLS, gone);
    repo.press("left right", cx);
    let changed = "     The code changed. Open Calls again.";
    assert_eq!(row(&repo, cx), changed);
    repo.harness.takod.answer_again(CALLS);
    repo.press("left right", cx);
    assert_eq!(row(&repo, cx), "   + main lib/net.ts:1");
}

#[gpui::test]
fn an_answer_for_another_version_is_no_answer(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let old = json!({"version": 0, "function": 7, "total": 0, "calls": []});
    repo.harness.takod.set_reply(CALLS, old);
    repo.open_calls(cx);
    assert_eq!(repo.calls(cx).unwrap(), ["sleep failed"]);
}

#[gpui::test]
fn the_card_doesnt_open_after_your_caret_left(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "starting", cx);
    repo.calls_fail("starting");
    repo.open_calls(cx);
    repo.click_at("./time", cx);
    repo.harness.takod.answer_again(CALLS);
    repo.server_is(repo.typescript_server("running"), cx);
    assert_eq!(repo.calls(cx), None);
    assert_eq!(repo.reason(cx), None);
}

#[gpui::test]
fn a_level_opens_after_the_editor_dropped_your_first_file(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    for number in 0..11 {
        let path = repo.file(&format!("lib/other-{number}.ts"));
        fs::write(&path, "").unwrap();
        repo.open_path(path, cx);
    }
    repo.click("call-chevron-0", cx);
    assert_eq!(repo.calls(cx).unwrap()[2], "   + main lib/net.ts:1");
    let asked = repo.sent(CALLS).pop().unwrap();
    assert_eq!(asked["path"], json!(repo.file("lib/other-10.ts")));
}

#[gpui::test]
fn a_server_that_stopped_can_be_asked_again(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.knows_callers();
    repo.calls_fail("running");
    repo.open_calls(cx);
    assert_eq!(repo.calls(cx).unwrap(), ["sleep failed"]);
    repo.click("ask-about-calls", cx);
    let asked = &repo.sent(method::ERROR_ASK)[0];
    let message = "tako can't find the callers. TypeScript didn't answer in time.";
    assert_eq!(asked["shown"]["message"], message);
    repo.harness.takod.answer_again(CALLS);
    repo.click("find-calls-again", cx);
    assert_eq!(repo.calls(cx).unwrap()[0], "sleep callers, 2");
}

#[gpui::test]
fn only_one_list_shows_at_a_time(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    repo.finds(PlaceKind::Uses, &[(NET, 0, 9), (NET, 2, 6)]);
    repo.press("shift-f12", cx);
    assert!(repo.list(cx).is_some());
    assert_eq!(repo.calls(cx), None);
    repo.open_calls(cx);
    assert_eq!(repo.list(cx), None);
    repo.press("shift-cmd-m", cx);
    assert!(repo.sees("problems", cx));
    assert_eq!(repo.calls(cx), None);
    repo.open_calls(cx);
    assert!(!repo.sees("problems", cx));
    repo.click("session-web", cx);
    assert_eq!(repo.calls(cx), None);
    repo.click("session-api", cx);
    assert!(repo.calls(cx).is_some());
}

#[gpui::test]
fn typing_ends_the_question_and_keeps_a_list_with_calls(cx: &mut TestAppContext) {
    let repo = with_calls(cx);
    repo.click_at("./time", cx);
    repo.type_text("x", cx);
    assert_eq!(repo.calls(cx).unwrap().len(), 3);
    repo.press("escape", cx);
    repo.calls_fail("starting");
    repo.server_is(repo.typescript_server("starting"), cx);
    repo.open_calls(cx);
    repo.a_moment_later(cx);
    assert_eq!(repo.calls(cx).unwrap(), ["sleep waiting"]);
    repo.type_text("x", cx);
    assert_eq!(repo.calls(cx), None);
}

#[gpui::test]
fn calls_runs_from_the_palette_only_when_a_server_answers(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.knows_callers();
    repo.click_at("sleep(200)", cx);
    repo.type_in_the_palette("calls", cx);
    repo.press("enter", cx);
    assert!(repo.sees("calls", cx));
    let quiet = Repo::with_a_server("typescript", "ask", cx);
    let why = quiet.why_it_waits("Calls", cx);
    assert_eq!(why.as_deref(), Some("No language server is running"));
}
