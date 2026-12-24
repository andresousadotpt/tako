use super::*;

const PLACES: &str = method::LANGUAGE_SERVER_PLACES;
const LIST: &str = "place-list";
const USES: [(&str, u32, u32); 3] = [(NET, 0, 9), (NET, 2, 6), (TIME, 1, 26)];

fn with_uses(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.finds(PlaceKind::Uses, &USES);
    repo.click_at("sleep(200)", cx);
    repo.press("shift-f12", cx);
    repo
}

impl Repo {
    pub(super) fn click_at(&self, text: &str, cx: &mut TestAppContext) {
        let place = self.place_of(text, cx);
        self.mouse(cx, |window| {
            window.simulate_click(place, Modifiers::default())
        });
    }

    fn is_not_ready(&self, server: &Value) {
        self.harness.takod.fail_with(PLACES, not_ready(server));
    }

    pub(super) fn typescript_server(&self, state: &str) -> Value {
        server(&self.worktree, "typescript", state)
    }

    pub(super) fn a_moment_later(&self, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn shift_f12_lists_the_uses_by_file(cx: &mut TestAppContext) {
    let repo = with_uses(cx);
    assert_eq!(repo.sent(PLACES)[0]["kind"], "uses");
    let shown = [
        "Uses of sleep, 3 in 2 files",
        "lib/net.ts 2",
        "> 1 import { sleep } from \"./time\"",
        "  3 await sleep(200)",
        "lib/time.ts 1",
        "  2 /* é */ export function sleep(ms: number) {}",
    ];
    assert_eq!(repo.list(cx).unwrap(), shown);
    assert!(repo.sees(LIST, cx));
}

#[gpui::test]
fn the_keys_move_and_open_and_the_list_stays(cx: &mut TestAppContext) {
    let repo = with_uses(cx);
    repo.press("down down down up down enter", cx);
    assert_eq!(repo.text(cx).as_deref(), Some(TIME_TEXT));
    assert_eq!(repo.caret(cx), (1, 25));
    assert!(repo.list(cx).unwrap()[5].starts_with("> 2"));
    repo.press("right", cx);
    assert_eq!(repo.caret(cx), (1, 26));
    repo.press("escape", cx);
    assert_eq!(repo.list(cx), None);
    repo.press("right", cx);
    assert_eq!(repo.caret(cx), (1, 27));
}

#[gpui::test]
fn esc_and_the_close_button_give_the_text_its_keys_back(cx: &mut TestAppContext) {
    let repo = with_uses(cx);
    let caret = repo.caret(cx);
    repo.press("escape", cx);
    assert!(!repo.sees(LIST, cx));
    repo.press("left", cx);
    assert_eq!(repo.caret(cx), (caret.0, caret.1 - 1));
    repo.press("shift-f12", cx);
    repo.click("close-places", cx);
    assert!(!repo.sees(LIST, cx));
    repo.press("left", cx);
    assert_eq!(repo.caret(cx), (caret.0, caret.1 - 2));
}

#[gpui::test]
fn a_click_opens_a_row(cx: &mut TestAppContext) {
    let repo = with_uses(cx);
    repo.click("place-row-0", cx);
    assert_eq!(repo.caret(cx), (0, 9));
    assert!(repo.sees(LIST, cx));
}

#[gpui::test]
fn the_list_goes_with_the_editor_and_with_its_session(cx: &mut TestAppContext) {
    let repo = with_uses(cx);
    repo.click("session-web", cx);
    assert_eq!(repo.list(cx), None);
    repo.click("session-api", cx);
    assert!(repo.list(cx).is_some());
    let editor = repo.editor(cx);
    editor.update(cx, |editor, cx| editor.close(cx));
    assert_eq!(repo.list(cx), None);
}

#[gpui::test]
fn more_uses_than_the_list_holds_show_the_full_count(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.finds(PlaceKind::Uses, &USES);
    repo.harness.takod.set_total_places(1_204);
    repo.click_at("sleep(200)", cx);
    repo.press("shift-f12", cx);
    assert_eq!(repo.list(cx).unwrap()[0], "Uses of sleep, 3 of 1,204");
}

#[gpui::test]
fn the_list_says_that_the_server_still_reads_the_repo(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "starting", cx);
    repo.is_not_ready(&repo.typescript_server("starting"));
    repo.finds(PlaceKind::Uses, &USES);
    repo.click_at("sleep(200)", cx);
    repo.press("shift-f12", cx);
    assert_eq!(repo.list(cx).unwrap(), ["Uses of sleep"]);
    assert!(repo.sees("places-message", cx));
    repo.press("left", cx);
    repo.harness.takod.answer_again(PLACES);
    repo.server_is(repo.typescript_server("running"), cx);
    assert_eq!(repo.list(cx).unwrap()[0], "Uses of sleep, 3 in 2 files");
    let caret = repo.caret(cx);
    repo.press("left", cx);
    assert_eq!(repo.caret(cx), (caret.0, caret.1 - 1));
}

#[gpui::test]
fn a_definition_opens_once_the_server_has_read_the_repo(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "starting", cx);
    repo.is_not_ready(&repo.typescript_server("starting"));
    repo.finds(PlaceKind::Definition, &[(TIME, 1, 26)]);
    repo.click_at("sleep(200)", cx);
    repo.press("f12", cx);
    assert_eq!(repo.list(cx).unwrap(), ["Definitions of sleep"]);
    repo.harness.takod.answer_again(PLACES);
    repo.server_is(repo.typescript_server("running"), cx);
    assert_eq!(repo.text(cx).as_deref(), Some(TIME_TEXT));
    assert_eq!(repo.list(cx), None);
}

#[gpui::test]
fn a_server_that_stopped_gets_try_again_and_ask_an_agent(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "failed", cx);
    repo.is_not_ready(&repo.typescript_server("failed"));
    repo.finds(PlaceKind::Uses, &USES);
    repo.click_at("sleep(200)", cx);
    repo.press("shift-f12", cx);
    assert_eq!(repo.list(cx).unwrap(), ["Uses of sleep"]);
    repo.click("ask-about-places", cx);
    let asked = &repo.sent(method::ERROR_ASK)[0];
    let message = "tako can't find the uses. TypeScript stopped before it answered.";
    assert_eq!(asked["shown"]["message"], message);
    assert_eq!(asked["source"]["path"], json!(repo.file(NET)));

    let running = repo.typescript_server("running");
    let takod = &repo.harness.takod;
    takod.set_reply(method::LANGUAGE_SERVER_START, running);
    takod.answer_again(PLACES);
    repo.click("find-places-again", cx);
    assert_eq!(repo.sent(method::LANGUAGE_SERVER_START).len(), 1);
    assert_eq!(repo.list(cx).unwrap()[0], "Uses of sleep, 3 in 2 files");
}

#[gpui::test]
fn a_running_server_with_no_answer_can_be_asked_again(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.is_not_ready(&repo.typescript_server("running"));
    repo.finds(PlaceKind::Uses, &USES);
    repo.click_at("sleep(200)", cx);
    repo.press("shift-f12", cx);
    assert!(repo.sees("places-message", cx));
    repo.harness.takod.answer_again(PLACES);
    repo.click("find-places-again", cx);
    assert_eq!(
        repo.sent(method::LANGUAGE_SERVER_START),
        Vec::<Value>::new()
    );
    assert_eq!(repo.list(cx).unwrap()[0], "Uses of sleep, 3 in 2 files");
}

#[gpui::test]
fn typing_ends_what_you_asked_and_keeps_a_list_with_places(cx: &mut TestAppContext) {
    let repo = with_uses(cx);
    repo.click_at("sleep(200)", cx);
    repo.type_text("x", cx);
    assert!(repo.list(cx).is_some());
    repo.press("shift-f12", cx);
    repo.type_text("x", cx);
    repo.a_moment_later(cx);
    assert_eq!(repo.sent(PLACES).len(), 1);
}
