use gpui::TestAppContext;
use serde_json::{Value, json};
use tako_protocol::{RpcError, code, method};
use tako_testkit::FakeTakod;

use super::super::Harness;
use super::{headings, press, titles, type_text};
use crate::pages::Page;
use crate::workspace::Selection;

fn hit(note: &str, title: &str) -> Value {
    json!({
        "path": format!("/Users/example/.tako/notes/{note}.md"), "kind": "note", "note": note,
        "title": title, "snippet": "", "bot": null, "repo": null, "author": null, "created": null,
    })
}

fn search(takod: std::sync::Arc<FakeTakod>, text: &str, cx: &mut TestAppContext) -> Harness {
    let harness = Harness::start_with(cx, takod, true);
    press(&harness, "cmd-k", cx);
    type_text(&harness, text, cx);
    harness
}

#[gpui::test]
fn it_finds_a_note_by_its_title_and_opens_it(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    let hits = [hit("keys", "Idempotency keys"), hit("retry", "Retry once")];
    takod.set_reply(method::DOCS_SEARCH, json!({"hits": hits}));
    let harness = search(takod, "idempotency", cx);
    let asked = harness.takod.sent(method::DOCS_SEARCH).pop().unwrap();
    assert_eq!(
        (&asked["query"], &asked["kinds"]),
        (&json!("idempotency"), &json!(["note"]))
    );
    assert!(headings(&harness, cx).contains(&"Notes".to_string()));
    assert!(titles(&harness, cx).contains(&"Idempotency keys".to_string()));
    assert!(!titles(&harness, cx).contains(&"Retry once".to_string()));

    harness.click("palette-note-keys", cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Notes));
    let read = harness.takod.sent(method::NOTE_GET);
    assert_eq!(read.first(), Some(&json!({"note": "keys"})));
}

#[gpui::test]
fn it_says_when_the_search_fails(cx: &mut TestAppContext) {
    let takod = FakeTakod::new();
    let error = RpcError::new(code::INTERNAL_ERROR, "the index is broken");
    takod.fail_with(method::DOCS_SEARCH, error);
    let harness = search(takod, "zebra", cx);
    assert!(headings(&harness, cx).contains(&"Notes".to_string()));
}

#[gpui::test]
fn new_note_opens_an_empty_note(cx: &mut TestAppContext) {
    let harness = search(FakeTakod::new(), "new note", cx);
    press(&harness, "enter", cx);
    assert_eq!(harness.selection(cx), Selection::Page(Page::Notes));
    assert!(harness.is_on_screen("note-editor", cx));
}
