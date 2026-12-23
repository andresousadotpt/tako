use super::*;

fn edits(repo: &Repo) -> Vec<Value> {
    repo.sent(method::LANGUAGE_SERVER_EDIT)
}

fn problems(repo: &Repo, version: i32, problems: Value) -> Value {
    json!({"path": repo.file(RETRY), "version": version, "problems": problems})
}

fn problem(severity: &str) -> Value {
    json!({
        "start": {"line": 3, "column": 13},
        "end": {"line": 3, "column": 18},
        "severity": severity,
        "message": "this function takes 1 argument",
    })
}

impl Repo {
    pub(super) fn found(&self, found: Value, cx: &mut TestAppContext) {
        let takod = &self.harness.takod;
        takod.notify_app(method::LANGUAGE_SERVER_PROBLEMS, Some(found));
        cx.run_until_parked();
    }

    pub(super) fn underlined(&self, cx: &mut TestAppContext) -> usize {
        let editor = self.editor(cx);
        let text = cx.read_entity(&editor, |editor, _| {
            editor.shown_file().unwrap().text.clone()
        });
        text.update(cx, |state, _| state.diagnostics_mut().unwrap().len())
    }
}

#[gpui::test]
fn a_file_opens_in_takod_with_its_text(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    let opened = json!({
        "session": "api",
        "path": repo.file(RETRY),
        "version": 1,
        "text": RETRY_TEXT,
    });
    assert_eq!(repo.sent(method::LANGUAGE_SERVER_OPEN), [opened]);
}

#[gpui::test]
fn edits_go_to_takod_in_order_with_byte_offsets(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.press("cmd-down", cx);
    let end = RETRY_TEXT.len();
    repo.type_text("é", cx);
    let first = json!({
        "path": repo.file(RETRY),
        "version": 2,
        "edits": [{"start": end, "old_end": end, "text": "é"}],
    });
    assert_eq!(edits(&repo), [first]);
    repo.type_text("ab", cx);
    assert_eq!(edits(&repo).len(), 1);
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    let second = json!({
        "path": repo.file(RETRY),
        "version": 3,
        "edits": [
            {"start": end + 2, "old_end": end + 2, "text": "a"},
            {"start": end + 3, "old_end": end + 3, "text": "b"},
        ],
    });
    assert_eq!(edits(&repo)[1..], [second]);
}

#[gpui::test]
fn an_edit_takod_refuses_opens_the_text_again(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    let refused = RpcError::invalid_params("an old version");
    repo.harness
        .takod
        .fail_with(method::LANGUAGE_SERVER_EDIT, refused);
    repo.type_text("x", cx);
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    let opened = repo.sent(method::LANGUAGE_SERVER_OPEN);
    assert_eq!(opened.len(), 2);
    assert_eq!(opened[1]["version"], 3);
    assert_eq!(opened[1]["text"], format!("x{RETRY_TEXT}"));
}

#[gpui::test]
fn takod_hears_about_a_save_after_the_edits_before_it(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.type_text("x", cx);
    repo.press("cmd-s", cx);
    cx.executor().advance_clock(Duration::from_millis(50));
    cx.run_until_parked();
    let saved = json!({"path": repo.file(RETRY)});
    assert_eq!(repo.sent(method::LANGUAGE_SERVER_SAVE), [saved]);
    let calls = repo.harness.takod.calls();
    let first = |method| calls.iter().position(|call| *call == method);
    assert!(first(method::LANGUAGE_SERVER_EDIT) < first(method::LANGUAGE_SERVER_SAVE));
}

#[gpui::test]
fn a_file_the_editor_drops_closes_in_takod(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    let editor = repo.editor(cx);
    editor.update(cx, |editor, cx| {
        editor.forget(&SessionId("api".to_string()), cx)
    });
    cx.run_until_parked();
    let closed = json!({"path": repo.file(RETRY)});
    assert_eq!(repo.sent(method::LANGUAGE_SERVER_CLOSE), [closed]);
    repo.click(RUST_FILE, cx);
    assert_eq!(repo.sent(method::LANGUAGE_SERVER_OPEN).len(), 2);
}

#[gpui::test]
fn problems_get_a_line_under_the_text_and_a_count(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    let found = problems(&repo, 1, json!([problem("error"), problem("warning")]));
    repo.found(found, cx);
    assert_eq!(repo.status(cx).as_deref(), Some("2 problems"));
    assert_eq!(repo.underlined(cx), 2);
    repo.found(problems(&repo, 1, json!([problem("error")])), cx);
    assert_eq!(repo.status(cx).as_deref(), Some("1 problem"));
    assert_eq!(repo.underlined(cx), 1);
}

#[gpui::test]
fn problems_of_an_older_text_are_dropped(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("rust", "running", cx);
    repo.type_text("x", cx);
    repo.found(problems(&repo, 1, json!([problem("error")])), cx);
    assert_eq!(repo.underlined(cx), 0);
    repo.found(problems(&repo, 2, json!([problem("error")])), cx);
    assert_eq!(repo.underlined(cx), 1);
}
