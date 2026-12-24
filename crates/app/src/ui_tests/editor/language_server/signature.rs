use tako_protocol::language_server::Signature;

use super::*;
use crate::ui_tests::editor::menu::right_click_in_the_text;

const SIGNATURE: &str = method::LANGUAGE_SERVER_SIGNATURE;
const CARD: &str = "signature-card";
const LABEL: &str = "withRetry(run: Task, retries?: number): void";

fn with_retry(active: Option<usize>) -> Signature {
    let spans = ["run: Task", "retries?: number"].map(|parameter| {
        let start = LABEL.find(parameter).unwrap();
        LineSpan {
            start: start as u32,
            end: (start + parameter.len()) as u32,
        }
    });
    Signature {
        label: LABEL.to_string(),
        parameters: spans.to_vec(),
        active,
        docs: Some("Runs it again when it fails.".to_string()),
    }
}

impl Repo {
    fn with_a_call(cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_server("typescript", "running", cx);
        repo.press("cmd-down", cx);
        repo.shows_parameter(Some(0));
        repo
    }

    fn shows_parameter(&self, active: Option<usize>) {
        self.harness.takod.set_signature(Some(with_retry(active)));
    }

    fn signature(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, _| editor.signature_text())
    }
}

fn lit(parameter: &str) -> Option<String> {
    Some(format!("{LABEL} [{parameter}]"))
}

#[gpui::test]
fn a_parenthesis_opens_the_card_and_a_comma_moves_it_on(cx: &mut TestAppContext) {
    let repo = Repo::with_a_call(cx);
    repo.type_and_wait("push", cx);
    assert_eq!(repo.sent(SIGNATURE), Vec::<Value>::new());
    repo.type_and_wait("(", cx);
    assert_eq!(repo.signature(cx), lit("run: Task"));
    assert!(repo.sees(CARD, cx));
    repo.type_and_wait("ab", cx);
    assert_eq!(repo.sent(SIGNATURE).len(), 1);
    repo.shows_parameter(Some(1));
    repo.type_and_wait(",", cx);
    assert_eq!(repo.signature(cx), lit("retries?: number"));
    assert_eq!(repo.sent(SIGNATURE).len(), 2);
}

#[gpui::test]
fn the_card_closes_when_the_call_ends_or_with_esc(cx: &mut TestAppContext) {
    let repo = Repo::with_a_call(cx);
    repo.type_and_wait("push(", cx);
    repo.press("escape", cx);
    assert_eq!(repo.signature(cx), None);
    repo.type_and_wait("a,", cx);
    assert!(repo.signature(cx).is_some());
    repo.harness.takod.set_signature(None);
    repo.type_and_wait(")", cx);
    assert_eq!(repo.signature(cx), None);
    assert_eq!(repo.reason(cx), None);
}

#[gpui::test]
fn the_card_follows_your_caret_to_another_parameter(cx: &mut TestAppContext) {
    let repo = Repo::with_a_call(cx);
    repo.shows_parameter(Some(1));
    repo.type_and_wait("push(a,b", cx);
    assert_eq!(repo.signature(cx), lit("retries?: number"));
    repo.shows_parameter(Some(0));
    repo.press_and_wait("left left", cx);
    assert_eq!(repo.signature(cx), lit("run: Task"));
}

#[gpui::test]
fn the_keys_the_menu_and_the_palette_ask_for_it(cx: &mut TestAppContext) {
    let repo = Repo::with_a_call(cx);
    repo.press_and_wait("shift-cmd-space", cx);
    assert!(repo.signature(cx).is_some());
    repo.press("escape", cx);
    right_click_in_the_text(&repo, cx);
    repo.click("editor-signature", cx);
    repo.wait_for_the_answers(cx);
    assert!(repo.signature(cx).is_some());
    repo.press("escape", cx);
    repo.type_in_the_palette("Signature help", cx);
    repo.press_and_wait("enter", cx);
    assert!(repo.signature(cx).is_some());
    assert_eq!(repo.sent(SIGNATURE).len(), 3);
}

#[gpui::test]
fn only_the_keys_say_that_there_is_no_call(cx: &mut TestAppContext) {
    let repo = Repo::with_a_call(cx);
    repo.harness.takod.set_signature(None);
    repo.type_and_wait("(", cx);
    assert_eq!(repo.reason(cx), None);
    repo.press_and_wait("shift-cmd-space", cx);
    assert_eq!(repo.reason(cx).as_deref(), Some("No function call here"));
    repo.press("escape", cx);
    assert_eq!(repo.reason(cx), None);
}

#[gpui::test]
fn the_keys_say_that_the_server_still_reads_the_repo(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "starting", cx);
    repo.press_and_wait("shift-cmd-space", cx);
    let waits = "TypeScript is reading the repo…\nPress ⇧⌘Space again when it's done.";
    assert_eq!(repo.reason(cx).as_deref(), Some(waits));
}

#[gpui::test]
fn an_answer_about_older_text_never_shows(cx: &mut TestAppContext) {
    let repo = Repo::with_a_call(cx);
    let old = json!({"version": 0, "signature": with_retry(Some(0))});
    repo.harness.takod.set_reply(SIGNATURE, old);
    repo.type_and_wait("push(", cx);
    assert_eq!(repo.sent(SIGNATURE).len(), 1);
    assert_eq!(repo.signature(cx), None);
}

#[gpui::test]
fn the_docs_show_with_no_marks(cx: &mut TestAppContext) {
    let repo = Repo::with_a_call(cx);
    let long = "é".repeat(301);
    let cut = format!("{}…", "é".repeat(300));
    for (docs, expected) in [
        (
            "Makes a [`Duration`](https://example.com/a) from **seconds**.",
            Some("Makes a Duration from seconds."),
        ),
        ("Calls [`run`] again.", Some("Calls run again.")),
        (long.as_str(), Some(cut.as_str())),
        ("", None),
    ] {
        let signature = Signature {
            docs: Some(docs.to_string()),
            ..with_retry(Some(0))
        };
        repo.harness.takod.set_signature(Some(signature));
        repo.type_and_wait("push(", cx);
        let editor = repo.editor(cx);
        let shown = cx.read_entity(&editor, |editor, _| editor.signature_docs());
        assert_eq!(shown.as_deref(), expected);
    }
}
