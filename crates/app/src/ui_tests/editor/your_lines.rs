use std::time::Duration;

use super::*;

fn wrote(repo: &Repo) -> Vec<(Value, Value)> {
    let sent = repo.harness.takod.sent(method::LEARNER_WROTE);
    sent.into_iter()
        .map(|own| (own["path"].clone(), own["lines"].clone()))
        .collect()
}

#[gpui::test]
fn a_save_says_how_many_lines_you_wrote(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    repo.type_text("new ", cx);
    repo.press("enter", cx);
    repo.type_text("line", cx);
    assert!(wrote(&repo).is_empty());
    repo.press("cmd-s", cx);
    assert_eq!(wrote(&repo), [(json!("lib/net.ts"), json!(2))]);
    repo.press("cmd-s", cx);
    assert_eq!(wrote(&repo).len(), 1);
}

#[gpui::test]
fn a_line_you_took_from_a_ghost_prediction_isnt_yours(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    let ghost = json!({"state": "line", "text": "retry()", "from": {"arm": "claude-1"}});
    repo.harness
        .takod
        .set_reply(method::GHOST_PREDICTION_ASK, ghost);
    repo.open_path(repo.file("lib/net.ts"), cx);
    repo.press("cmd-down enter", cx);
    repo.type_text("send()", cx);
    repo.press("enter", cx);
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    repo.click("ghost-prediction-chip", cx);
    repo.press("cmd-down", cx);
    repo.type_text("done()", cx);
    repo.press("cmd-s", cx);
    let text = "one\ntwo\nthree\n\nretry()\ndone()";
    assert_eq!(repo.on_disk("lib/net.ts"), text);
    assert_eq!(wrote(&repo), [(json!("lib/net.ts"), json!(1))]);
}

#[gpui::test]
fn a_file_you_look_at_long_enough_is_read(cx: &mut TestAppContext) {
    let repo = Repo::with_two_files(cx);
    repo.click("path-0-0", cx);
    let read = || repo.harness.takod.sent(method::LEARNER_READ);
    assert!(read().is_empty());
    for _ in 0..5 {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    }
    assert_eq!(read().len(), 1);
    assert_eq!(read()[0]["path"], "lib/net.ts");
}
