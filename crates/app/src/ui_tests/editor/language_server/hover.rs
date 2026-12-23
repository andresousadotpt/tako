use super::*;

const HOVER: &str = method::LANGUAGE_SERVER_HOVER;
const CARD: &str = "hover-card";

fn with_a_card(cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let about = "```typescript\nfunction sleep(ms: number): void\n```\nWaits.";
    let takod = &repo.harness.takod;
    takod.set_reply(HOVER, json!({"version": 1, "text": about}));
    repo.finds(PlaceKind::Definition, &[(TIME, 1, 26)]);
    repo.finds(PlaceKind::Uses, &[(NET, 0, 9), (NET, 2, 6)]);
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
    let time = FilePlace {
        path: linked.join(TIME),
        ..repo.place(TIME, 1, 26)
    };
    let takod = &repo.harness.takod;
    takod.set_reply(HOVER, json!({"version": 1, "text": "sleep"}));
    takod.set_places(PlaceKind::Definition, vec![time]);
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

#[gpui::test]
fn the_card_counts_the_uses(cx: &mut TestAppContext) {
    let repo = with_a_card(cx);
    let used = "lib/time.ts · used in 2 places";
    assert_eq!(repo.hover_card_place(cx).as_deref(), Some(used));
    repo.click("hover-find-uses", cx);
    assert!(!repo.sees(CARD, cx));
    let shown = repo.list(cx).unwrap();
    assert_eq!(shown[0], "Uses of sleep, 2 in 1 file");
}

#[gpui::test]
fn on_the_definition_the_card_offers_only_its_uses(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.harness
        .takod
        .set_reply(HOVER, json!({"version": 1, "text": "sleep"}));
    repo.finds(PlaceKind::Definition, &[(NET, 0, 9)]);
    repo.finds(PlaceKind::Uses, &[(NET, 2, 6)]);
    repo.rest_on("sleep }", cx);
    assert!(repo.sees("hover-find-uses", cx));
    assert!(!repo.sees("hover-go-to-definition", cx));
}

#[gpui::test]
fn the_card_counts_the_uses_of_a_name_with_no_definition(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    repo.harness
        .takod
        .set_reply(HOVER, json!({"version": 1, "text": "sleep"}));
    repo.finds(PlaceKind::Uses, &[(NET, 2, 6)]);
    repo.rest_on("sleep(200)", cx);
    let used = repo.hover_card_place(cx);
    assert_eq!(used.as_deref(), Some("used in 1 place"));
    assert!(repo.sees("hover-find-uses", cx));
    assert!(!repo.sees("hover-go-to-definition", cx));
}
