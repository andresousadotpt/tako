use super::*;

const LINK: &str = "https://github.com/acme/sync-service/pull/88/files#diff-1";

fn open_with(text: &str, cx: &mut TestAppContext) -> Harness {
    let harness = open_api_session(vec![], cx);
    press(&harness, "cmd-k", cx);
    type_text(&harness, text, cx);
    harness
}

#[gpui::test]
fn a_link_to_a_pull_request_shows_one_row(cx: &mut TestAppContext) {
    let harness = open_with(LINK, cx);
    assert_eq!(titles(&harness, cx), ["Read pull request #88"]);
    assert_eq!(
        selected(&harness, cx).as_deref(),
        Some("Read pull request #88")
    );
    assert_eq!(hints(&harness, cx), [labels::OPEN_HINT]);
}

#[gpui::test]
fn a_link_tako_cant_read_is_only_text(cx: &mut TestAppContext) {
    let harness = open_with("https://github.com/acme/sync-service/issues/88", cx);
    let rows = titles(&harness, cx);
    assert!(rows.iter().all(|row| !row.starts_with("Read pull request")));
    assert!(!rows.is_empty());
}

#[gpui::test]
fn enter_reads_the_pull_request_in_a_new_session(cx: &mut TestAppContext) {
    let harness = open_with(LINK, cx);
    press(&harness, "enter", cx);
    let sent = harness.takod.sent(method::PULL_REQUEST_READ);
    let url = "https://github.com/acme/sync-service/pull/88";
    assert_eq!(sent, [json!({"url": url})]);
    assert!(!is_open(&harness, cx));
    let api = Selection::Session(SessionId("api".to_string()));
    assert!(matches!(harness.selection(cx), Selection::Session(_)));
    assert_ne!(harness.selection(cx), api);
}

#[gpui::test]
fn an_error_keeps_the_palette_open(cx: &mut TestAppContext) {
    let harness = open_with(LINK, cx);
    harness
        .takod
        .fail_with(method::PULL_REQUEST_READ, RpcError::invalid_params("no"));
    press(&harness, "enter", cx);
    assert!(is_open(&harness, cx));
    assert!(harness.is_on_screen("palette-error", cx));
}
