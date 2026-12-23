use super::*;

const PLACES: &str = method::LANGUAGE_SERVER_PLACES;

impl Repo {
    fn cmd_click(&self, text: &str, cx: &mut TestAppContext) {
        let place = self.place_of(text, cx);
        self.mouse(cx, |window| {
            window.simulate_click(place, Modifiers::command())
        });
    }

    fn shown_path(&self, cx: &mut TestAppContext) -> PathBuf {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| {
            editor.shown_file().unwrap().key.path.clone()
        })
    }
}

fn column_in_bytes(text: &str, name: &str) -> u32 {
    let line = text.lines().find(|line| line.contains(name)).unwrap();
    line.find(name).unwrap() as u32
}

#[gpui::test]
fn cmd_click_goes_to_a_definition_in_a_rust_file(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.finds(PlaceKind::Definition, &[(RETRY, 1, 3)]);
    repo.cmd_click("delay();", cx);
    let asked = &repo.sent(PLACES)[0];
    assert_eq!(asked["path"], json!(repo.file(RETRY)));
    assert_eq!(asked["kind"], "definition");
    assert_eq!(asked["at"]["line"], 3);
    let start = 4 + CALL_IN_RUST.find("delay").unwrap() as u64;
    let column = asked["at"]["column"].as_u64().unwrap();
    assert!((start..start + 8).contains(&column), "{column}");
    assert_eq!(repo.caret(cx), (1, 3));
}

#[gpui::test]
fn cmd_click_goes_to_a_definition_in_a_typescript_file(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "running", cx);
    let column = column_in_bytes(TIME_TEXT, "sleep");
    repo.finds(PlaceKind::Definition, &[(TIME, 1, column)]);
    repo.cmd_click("sleep(200)", cx);
    assert_eq!(repo.shown_path(cx), repo.file(TIME));
    assert_eq!(repo.caret(cx), (1, column - 1));
    repo.press("ctrl--", cx);
    assert_eq!(repo.shown_path(cx), repo.file(NET));
    assert_eq!(repo.caret(cx).0, 2);
}

#[gpui::test]
fn f12_lists_several_definitions_in_the_servers_order(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.finds(PlaceKind::Definition, &[(RETRY, 2, 3), (RETRY, 1, 3)]);
    repo.cmd_click("delay();", cx);
    let shown = [
        "Definitions of delay, 2 in 1 file",
        "src/retry.rs 2",
        "> 3 fn main() {",
        "  2 fn delay() {}",
    ];
    assert_eq!(repo.list(cx).unwrap(), shown);
}

fn on_the_definition(answers_its_own_place: bool, cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_a_server("rust", "running", cx);
    if answers_its_own_place {
        repo.finds(PlaceKind::Definition, &[(RETRY, 1, 3)]);
    }
    repo
}

const DEFINITION: &str = "delay() {}";
const ONE_USE: (&str, u32, u32) = (RETRY, 3, 13);

fn the_only_use_opens(repo: &Repo, cx: &mut TestAppContext) {
    repo.finds(PlaceKind::Uses, &[ONE_USE]);
    repo.cmd_click(DEFINITION, cx);
    assert_eq!(repo.caret(cx), (3, 12));
    assert_eq!(repo.list(cx), None);
    repo.press("up up home right right right right", cx);
    assert_eq!(repo.caret(cx), (1, 4));
    repo.press("f12", cx);
    assert_eq!(repo.caret(cx), (3, 12));
}

fn several_uses_show_in_the_list(repo: &Repo, cx: &mut TestAppContext) {
    repo.finds(PlaceKind::Uses, &[ONE_USE, (NET, 2, 6)]);
    repo.cmd_click(DEFINITION, cx);
    for _ in 0..2 {
        let shown = repo.list(cx).unwrap();
        assert_eq!(shown[0], "Uses of delay, 2 in 2 files");
        assert_eq!(shown.len(), 5);
        repo.press("escape", cx);
        assert_eq!(repo.list(cx), None);
        repo.press("f12", cx);
    }
}

#[gpui::test]
fn on_a_definition_with_one_use_f12_and_cmd_click_open_it(cx: &mut TestAppContext) {
    let repo = on_the_definition(true, cx);
    the_only_use_opens(&repo, cx);
}

#[gpui::test]
fn on_a_definition_the_server_says_nothing_about_the_only_use_opens(cx: &mut TestAppContext) {
    let repo = on_the_definition(false, cx);
    the_only_use_opens(&repo, cx);
}

#[gpui::test]
fn on_a_definition_with_several_uses_f12_and_cmd_click_list_them(cx: &mut TestAppContext) {
    let repo = on_the_definition(true, cx);
    several_uses_show_in_the_list(&repo, cx);
}

#[gpui::test]
fn on_a_definition_the_server_says_nothing_about_the_uses_show(cx: &mut TestAppContext) {
    let repo = on_the_definition(false, cx);
    several_uses_show_in_the_list(&repo, cx);
}

#[gpui::test]
fn on_a_definition_nothing_uses_the_list_says_so(cx: &mut TestAppContext) {
    let repo = on_the_definition(true, cx);
    repo.cmd_click(DEFINITION, cx);
    assert_eq!(repo.list(cx).unwrap(), ["Uses of delay"]);
    assert!(repo.sees("places-message", cx));
    repo.type_text("x", cx);
    assert_eq!(repo.list(cx), None);
}

#[gpui::test]
fn the_mouse_never_takes_the_place_of_what_you_asked(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.type_text("x", cx);
    repo.finds(PlaceKind::Definition, &[(RETRY, 1, 3)]);
    repo.press("f12", cx);
    let place = repo.place_of("main", cx);
    repo.mouse(cx, |window| {
        window.simulate_mouse_move(place, None, Modifiers::command())
    });
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    assert_eq!(repo.sent(PLACES).len(), 1);
    assert_eq!(repo.caret(cx), (1, 3));
}

#[gpui::test]
fn no_definition_found_shows_for_three_seconds(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.finds(PlaceKind::Definition, &[]);
    repo.press("f12", cx);
    assert_eq!(repo.status(cx).as_deref(), Some("No definition found"));
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    let running = "No problems · cargo check is off";
    assert_eq!(repo.status(cx).as_deref(), Some(running));
}

#[gpui::test]
fn a_server_that_is_off_never_says_no_definition_found(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "ask", cx);
    let error = not_ready(&repo.rust_server("ask"));
    repo.harness.takod.fail_with(PLACES, error);
    repo.press("f12", cx);
    let asks = "rust-analyzer is off until you choose";
    assert_eq!(repo.status(cx).as_deref(), Some(asks));
}

#[gpui::test]
fn an_answer_for_an_older_version_is_dropped(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.type_text("x", cx);
    let older = json!({"version": 1, "total": 1, "places": [repo.place(RETRY, 1, 3)]});
    repo.harness.takod.set_reply(PLACES, older);
    repo.press("f12", cx);
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    assert_eq!(repo.sent(PLACES)[0]["version"], 2);
    assert_eq!(repo.caret(cx), (0, 1));
}

#[gpui::test]
fn a_definition_doesnt_open_after_the_caret_moved(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.type_text("x", cx);
    repo.harness.takod.set_reply(
        PLACES,
        json!({"version": 2, "total": 1, "places": [repo.place(RETRY, 1, 3)]}),
    );
    repo.press("f12", cx);
    repo.press("right", cx);
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    assert_eq!(repo.sent(PLACES).len(), 1);
    assert_eq!(repo.caret(cx), (0, 2));
}

#[gpui::test]
fn the_mouse_on_one_name_asks_for_its_definition_once(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.finds(PlaceKind::Definition, &[(RETRY, 1, 3)]);
    for name in ["delay();", "elay();", "lay();"] {
        let place = repo.place_of(name, cx);
        repo.mouse(cx, |window| {
            window.simulate_mouse_move(place, None, Modifiers::command())
        });
    }
    assert_eq!(repo.sent(PLACES).len(), 1);
}
