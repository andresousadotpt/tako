use tako_protocol::language_server::{CompletionRow, CompletionRowDocs, TextSpan};

use super::*;
use crate::ui_tests::editor::menu::right_click_in_the_text;

mod blank;
mod imports;
mod list;

const COMPLETE: &str = method::LANGUAGE_SERVER_COMPLETE;
const DOCS: &str = method::LANGUAGE_SERVER_COMPLETION_DOCS;
const LAST_LINE: u32 = 3;

fn row(label: &str, detail: Option<&str>, typed: u32) -> CompletionRow {
    let place = |column| TextPlace {
        line: LAST_LINE,
        column,
    };
    CompletionRow {
        label: label.to_string(),
        detail: detail.map(str::to_string),
        span: TextSpan {
            start: place(0),
            end: place(typed),
        },
        text: label.to_string(),
        needs_import: false,
    }
}

fn docs(detail: &str) -> CompletionRowDocs {
    CompletionRowDocs {
        detail: Some(detail.to_string()),
        code: Some(format!("const it: {detail}")),
        docs: Some(format!("A {detail}.")),
        import: Vec::new(),
    }
}

impl Repo {
    fn at_the_end_of(language: &str, state: &str, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_server(language, state, cx);
        repo.press("cmd-down", cx);
        repo
    }

    fn with_two_names(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::at_the_end_of("typescript", "running", cx);
        repo.finds_names(&["wait", "window"], 1);
        repo
    }

    fn finds_names(&self, labels: &[&str], typed: u32) {
        let rows = labels.iter().map(|label| row(label, None, typed));
        self.harness
            .takod
            .set_completion(rows.collect(), Vec::new());
    }

    fn list_of_names(&self, cx: &mut TestAppContext) -> Option<Vec<String>> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| editor.names_text(cx))
    }

    fn last_line(&self, cx: &mut TestAppContext) -> String {
        let text = self.text(cx).unwrap();
        text.lines()
            .skip(LAST_LINE as usize)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn use_completion(&self, setting: Value, cx: &mut TestAppContext) {
        let settings = json!({"completion": setting});
        let takod = &self.harness.takod;
        takod.set_settings_file(settings.as_object().unwrap().clone());
        let changed = json!({"keys": [["completion"]]});
        takod.notify_app(method::SETTINGS_CHANGED, Some(changed));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn the_first_letter_of_a_word_opens_the_list(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    assert_eq!(repo.list_of_names(cx), None);
    repo.type_and_wait("w", cx);
    assert_eq!(repo.list_of_names(cx).unwrap(), ["wait", "window"]);
    let asked = &repo.sent(COMPLETE)[0];
    assert_eq!(asked["at"], json!({"line": LAST_LINE, "column": 1}));
    assert_eq!(asked["asked"], "typing");
    let sent = repo.sent(method::LANGUAGE_SERVER_EDIT);
    assert_eq!(asked["version"], sent.last().unwrap()["version"]);
}

#[gpui::test]
fn tab_and_enter_take_the_first_row(cx: &mut TestAppContext) {
    for key in ["tab", "enter"] {
        let repo = Repo::with_two_names(cx);
        repo.type_and_wait("w", cx);
        repo.press_and_wait(key, cx);
        assert_eq!(repo.last_line(cx), "wait", "{key}");
        assert_eq!(repo.list_of_names(cx), None, "{key}");
        assert_eq!(repo.sent(COMPLETE).len(), 1, "{key}");
        repo.press_and_wait(key, cx);
        let after = if key == "tab" { "wait  " } else { "wait\n" };
        let text = repo.text(cx).unwrap();
        assert!(text.ends_with(after), "{key}: {text:?}");
    }
}

#[gpui::test]
fn the_arrows_pick_another_row(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.type_and_wait("w", cx);
    repo.press("down", cx);
    repo.press_and_wait("tab", cx);
    assert_eq!(repo.last_line(cx), "window");
}

#[gpui::test]
fn only_a_plain_enter_takes_a_row(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.type_and_wait("w", cx);
    repo.press("cmd-enter", cx);
    assert_eq!(repo.last_line(cx), "w");
}

#[gpui::test]
fn a_row_with_the_same_text_leaves_the_next_word_alone(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.finds_names(&["w", "window"], 1);
    repo.type_and_wait("w", cx);
    repo.press_and_wait("enter", cx);
    assert_eq!(repo.last_line(cx), "w");
    assert_eq!(repo.list_of_names(cx), None);
    repo.type_and_wait(" w", cx);
    assert!(repo.list_of_names(cx).is_some());
}

#[gpui::test]
fn tab_with_no_list_indents_as_before(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.press_and_wait("tab", cx);
    assert_eq!(repo.last_line(cx), "  ");
    assert_eq!(repo.sent(COMPLETE), Vec::<Value>::new());
}

#[gpui::test]
fn a_row_you_take_before_the_next_answer_replaces_the_whole_word(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.type_and_wait("w", cx);
    let method = COMPLETE;
    repo.harness.takod.time_out_on(method);
    repo.type_text("in", cx);
    assert_eq!(repo.list_of_names(cx).unwrap(), ["window"]);
    repo.press("tab", cx);
    assert_eq!(repo.last_line(cx), "window");
}

#[gpui::test]
fn esc_closes_the_list_until_the_next_word(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.type_and_wait("w", cx);
    repo.press("escape", cx);
    assert_eq!(repo.list_of_names(cx), None);
    repo.finds_names(&["wait", "window"], 2);
    repo.type_and_wait("i", cx);
    assert_eq!(repo.list_of_names(cx), None);
    assert_eq!(repo.last_line(cx), "wi");
    repo.press_and_wait("ctrl-space", cx);
    assert_eq!(repo.list_of_names(cx).unwrap(), ["wait", "window"]);
    repo.press("escape", cx);
    repo.type_and_wait(" w", cx);
    assert!(repo.list_of_names(cx).is_some());
}

#[gpui::test]
fn leaving_the_word_closes_the_list(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    for leave in ["space", "left", "backspace", "cmd-up"] {
        repo.type_and_wait(" w", cx);
        assert!(repo.list_of_names(cx).is_some(), "{leave}");
        repo.press_and_wait(leave, cx);
        assert_eq!(repo.list_of_names(cx), None, "{leave}");
        repo.press("cmd-down", cx);
    }
}

#[gpui::test]
fn control_space_opens_the_list_where_nothing_is_typed(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.finds_names(&["wait", "window"], 0);
    repo.press_and_wait("ctrl-space", cx);
    assert_eq!(repo.sent(COMPLETE)[0]["asked"], "key");
    assert_eq!(repo.list_of_names(cx).unwrap(), ["wait", "window"]);
    repo.press("enter", cx);
    assert_eq!(repo.last_line(cx), "wait");
}

#[gpui::test]
fn only_control_space_says_that_nothing_matches(cx: &mut TestAppContext) {
    let repo = Repo::at_the_end_of("typescript", "running", cx);
    repo.type_and_wait("q", cx);
    assert_eq!(repo.reason(cx), None);
    repo.press_and_wait("ctrl-space", cx);
    assert_eq!(repo.reason(cx).as_deref(), Some("No names found"));
    assert!(repo.sees("editor-reason", cx));
    repo.press("escape", cx);
    assert_eq!(repo.reason(cx), None);
    repo.press_and_wait("ctrl-space", cx);
    repo.type_and_wait("q", cx);
    assert_eq!(repo.reason(cx), None);
}

#[gpui::test]
fn control_space_says_that_the_server_still_reads_the_repo(cx: &mut TestAppContext) {
    let repo = Repo::at_the_end_of("rust", "starting", cx);
    repo.type_and_wait("w", cx);
    assert_eq!(repo.reason(cx), None);
    repo.press_and_wait("ctrl-space", cx);
    let waits = "rust-analyzer is reading the repo…\nPress ⌃Space again when it's done.";
    assert_eq!(repo.reason(cx).as_deref(), Some(waits));
    assert_eq!(repo.sent(COMPLETE), Vec::<Value>::new());
    repo.server_is(repo.rust_server("ask"), cx);
    repo.press_and_wait("ctrl-space", cx);
    let none = "No language server is running";
    assert_eq!(repo.reason(cx).as_deref(), Some(none));
}

#[gpui::test]
fn an_answer_about_older_text_never_shows(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    let old = json!({"version": 0, "rows": [row("wait", None, 1)]});
    repo.harness.takod.set_reply(COMPLETE, old);
    repo.type_and_wait("w", cx);
    assert_eq!(repo.sent(COMPLETE).len(), 1);
    assert_eq!(repo.list_of_names(cx), None);
}

#[gpui::test]
fn an_answer_for_a_word_you_left_never_shows(cx: &mut TestAppContext) {
    for (leave, line) in [("space", "w "), ("left", "w")] {
        let repo = Repo::with_two_names(cx);
        let window = repo.harness.window(cx);
        cx.simulate_keystrokes(window.into(), "w");
        cx.simulate_keystrokes(window.into(), leave);
        repo.wait_for_the_answers(cx);
        assert_eq!(repo.list_of_names(cx), None, "{leave}");
        assert_eq!(repo.last_line(cx), line);
    }
}

#[gpui::test]
fn a_row_you_take_never_opens_the_list_again(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.finds_names(&["w", "window"], 0);
    repo.press_and_wait("ctrl-space", cx);
    repo.press_and_wait("enter", cx);
    assert_eq!(repo.last_line(cx), "w");
    assert_eq!(repo.list_of_names(cx), None);
}

#[gpui::test]
fn on_request_only_control_space_opens_the_list(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.use_completion(json!("on_request"), cx);
    repo.type_and_wait("w", cx);
    assert_eq!(repo.list_of_names(cx), None);
    repo.press_and_wait("ctrl-space", cx);
    assert!(repo.list_of_names(cx).is_some());
    repo.finds_names(&["wait", "window"], 2);
    repo.type_and_wait("i", cx);
    assert!(repo.list_of_names(cx).is_some());
}

#[gpui::test]
fn off_opens_no_list_at_all(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    for off in [json!("off"), json!(false)] {
        repo.use_completion(off, cx);
        repo.type_and_wait("w", cx);
        repo.press_and_wait("ctrl-space", cx);
        assert_eq!(repo.list_of_names(cx), None);
        assert_eq!(repo.reason(cx), None);
    }
    assert_eq!(repo.sent(COMPLETE), Vec::<Value>::new());
    let why = repo.why_it_waits("Completion", cx);
    assert_eq!(why.as_deref(), Some("Completion is off"));
    repo.use_completion(json!("as_you_type"), cx);
    repo.type_and_wait(" w", cx);
    assert!(repo.list_of_names(cx).is_some());
}

#[gpui::test]
fn the_docs_come_after_the_list(cx: &mut TestAppContext) {
    let repo = Repo::at_the_end_of("typescript", "running", cx);
    let rows = vec![row("wait", None, 1), row("window", Some("Window"), 1)];
    let learned = vec![docs("number"), docs("Window")];
    repo.harness.takod.set_completion(rows, learned);
    repo.type_and_wait("w", cx);
    let shown = ["wait number", "window Window"];
    assert_eq!(repo.list_of_names(cx).unwrap(), shown);
    let editor = repo.editor(cx);
    let first = cx.read_entity(&editor, |editor, cx| editor.picked_docs(cx));
    assert_eq!(first.as_deref(), Some("A number."));
    assert_eq!(repo.sent(DOCS).len(), 1);
    assert_eq!(
        repo.sent(DOCS)[0]["version"],
        repo.sent(COMPLETE)[0]["version"]
    );
}

#[gpui::test]
fn a_finished_word_keeps_enter_for_a_new_line(cx: &mut TestAppContext) {
    let repo = Repo::at_the_end_of("typescript", "running", cx);
    repo.finds_names(&["w"], 1);
    repo.type_and_wait("w", cx);
    assert_eq!(repo.list_of_names(cx), None);
    repo.press("enter", cx);
    assert!(repo.text(cx).unwrap().ends_with("w\n"));
}

#[gpui::test]
fn the_menu_and_the_palette_open_the_list(cx: &mut TestAppContext) {
    let repo = Repo::with_two_names(cx);
    repo.finds_names(&["wait", "window"], 0);
    right_click_in_the_text(&repo, cx);
    repo.click("editor-completion", cx);
    repo.wait_for_the_answers(cx);
    assert!(repo.list_of_names(cx).is_some());
    repo.press("escape", cx);
    repo.type_in_the_palette("Completion", cx);
    repo.press_and_wait("enter", cx);
    assert!(repo.list_of_names(cx).is_some());
    assert_eq!(repo.sent(COMPLETE).len(), 2);
}
