use super::*;

const PLACES: &str = method::LANGUAGE_SERVER_PLACES;

impl Repo {
    fn finds(&self, places: &[(&str, u32, u32)]) {
        let places: Vec<Value> = places
            .iter()
            .map(|(path, line, column)| {
                json!({"path": self.file(path), "at": {"line": line, "column": column}})
            })
            .collect();
        let found = json!({"version": 1, "places": places});
        self.harness.takod.set_reply(PLACES, found);
    }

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
    repo.finds(&[(RETRY, 1, 3)]);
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
    repo.finds(&[(TIME, 1, column)]);
    repo.cmd_click("sleep(200)", cx);
    assert_eq!(repo.shown_path(cx), repo.file(TIME));
    assert_eq!(repo.caret(cx), (1, column - 1));
    repo.press("ctrl--", cx);
    assert_eq!(repo.shown_path(cx), repo.file(NET));
    assert_eq!(repo.caret(cx).0, 2);
}

#[gpui::test]
fn f12_takes_the_first_of_several_definitions(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.finds(&[(RETRY, 2, 3), (RETRY, 1, 3)]);
    repo.press("down f12", cx);
    assert_eq!(repo.caret(cx), (2, 3));
}

#[gpui::test]
fn no_definition_found_shows_for_three_seconds(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.finds(&[]);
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
    repo.finds(&[(RETRY, 1, 3)]);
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
        json!({"version": 2, "places": [{"path": repo.file(RETRY), "at": {"line": 1, "column": 3}}]}),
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
    repo.finds(&[(RETRY, 1, 3)]);
    for name in ["delay();", "elay();", "lay();"] {
        let place = repo.place_of(name, cx);
        repo.mouse(cx, |window| {
            window.simulate_mouse_move(place, None, Modifiers::command())
        });
    }
    assert_eq!(repo.sent(PLACES).len(), 1);
}
