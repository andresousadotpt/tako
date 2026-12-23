use super::*;

const HOVER: &str = method::LANGUAGE_SERVER_HOVER;
const CARD: &str = "hover-card";

fn with_a_card(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let about = "```typescript\nfunction sleep(ms: number): void\n```\nWaits.";
    let takod = &repo.harness.takod;
    takod.set_reply(HOVER, json!({"version": 1, "text": about}));
    let time = json!({"path": repo.file(TIME), "at": {"line": 1, "column": 25}});
    takod.set_reply(
        method::LANGUAGE_SERVER_PLACES,
        json!({"version": 1, "places": [time]}),
    );
    repo.rest_on("sleep(200)", cx);
    repo
}

#[gpui::test]
fn the_mouse_on_a_name_shows_its_card(cx: &mut TestAppContext) {
    let repo = with_a_card(cx);
    assert!(repo.sees(CARD, cx));
    assert!(repo.sees("hover-file", cx));
    assert_eq!(repo.sent(HOVER)[0]["at"]["line"], 2);
}

#[gpui::test]
fn the_card_names_a_file_you_reach_through_a_link(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let linked = repo.root.join("linked");
    symlink(&repo.worktree, &linked).unwrap();
    let time = json!({"path": linked.join(TIME), "at": {"line": 1, "column": 25}});
    let takod = &repo.harness.takod;
    takod.set_reply(HOVER, json!({"version": 1, "text": "sleep"}));
    takod.set_reply(
        method::LANGUAGE_SERVER_PLACES,
        json!({"version": 1, "places": [time]}),
    );
    repo.rest_on("sleep(200)", cx);
    let editor = repo.editor(cx);
    let file = cx.read_entity(&editor, |editor, _| editor.hovered_file());
    assert_eq!(file.as_deref(), Some(TIME));
}

#[gpui::test]
fn the_card_goes_to_the_definition(cx: &mut TestAppContext) {
    let repo = with_a_card(cx);
    repo.click("hover-go-to-definition", cx);
    assert_eq!(repo.text(cx).as_deref(), Some(TIME_TEXT));
    assert!(!repo.sees(CARD, cx));
}

#[gpui::test]
fn f12_uses_the_name_of_the_open_card(cx: &mut TestAppContext) {
    let repo = with_a_card(cx);
    assert_eq!(repo.caret(cx), (0, 0));
    repo.press("f12", cx);
    assert_eq!(repo.text(cx).as_deref(), Some(TIME_TEXT));
}

#[gpui::test]
fn the_card_closes_when_the_mouse_leaves(cx: &mut TestAppContext) {
    let repo = with_a_card(cx);
    repo.harness.hover(CARD, cx);
    assert!(repo.sees(CARD, cx));
    repo.harness.hover("session-api", cx);
    assert!(!repo.sees(CARD, cx));
}

#[gpui::test]
fn esc_typing_and_a_click_close_the_card(cx: &mut TestAppContext) {
    let repo = with_a_card(cx);
    repo.press("escape", cx);
    assert!(!repo.sees(CARD, cx));
    repo.rest_on("import", cx);
    repo.rest_on("sleep(200)", cx);
    assert!(repo.sees(CARD, cx));
    repo.type_text("x", cx);
    assert!(!repo.sees(CARD, cx));
}

#[gpui::test]
fn a_name_with_no_definition_shows_only_the_text(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let takod = &repo.harness.takod;
    takod.set_reply(HOVER, json!({"version": 1, "text": "const wait: 200"}));
    repo.rest_on("sleep(200)", cx);
    assert!(repo.sees(CARD, cx));
    assert!(!repo.sees("hover-file", cx));
    assert!(!repo.sees("hover-go-to-definition", cx));
}

#[gpui::test]
fn nothing_shows_when_the_server_knows_nothing(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.rest_on("sleep(200)", cx);
    assert_eq!(repo.sent(HOVER).len(), 1);
    assert!(!repo.sees(CARD, cx));
}

#[gpui::test]
fn a_server_that_is_off_gets_no_question(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "ask", cx);
    repo.rest_on("sleep(200)", cx);
    assert_eq!(repo.sent(HOVER), Vec::<Value>::new());
}
