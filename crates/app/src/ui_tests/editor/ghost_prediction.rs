use std::time::Duration;

use tako_protocol::RpcError;

use super::*;

const NET: &str = "lib/net.ts";
const TIME: &str = "lib/time.ts";
const ASK: &str = method::GHOST_PREDICTION_ASK;
const CHIP: &str = "ghost-prediction-chip";
const TEXT: &str = "try {\n    push()\n}\n";
const LINE: &str = "await sleep(backoff(i))";
const TAKE_WITH_A_CLICK: &str = "claude-1 · Click to take";

fn line(text: &str) -> Value {
    json!({"state": "line", "text": text, "from": {"arm": "claude-1"}})
}

impl Repo {
    fn predicting(answer: Value, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_two_files(cx);
        fs::write(repo.file(NET), TEXT).unwrap();
        repo.harness.takod.set_reply(ASK, answer);
        repo.open_path(repo.file(NET), cx);
        repo
    }

    fn write_a_line(&self, text: &str, cx: &mut TestAppContext) {
        self.press("cmd-up down cmd-right enter", cx);
        self.type_text(text, cx);
    }

    fn pause(&self, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }

    fn predictions(&self) -> Vec<Value> {
        self.harness.takod.sent(ASK)
    }

    fn ghost(&self, cx: &mut TestAppContext) -> Option<(usize, String, String)> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| editor.shown_ghost(cx))
    }

    fn ghost_status(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| {
            let note = editor.ghost_note(editor.shown_file()?, cx)?;
            Some(note.to_string())
        })
    }

    fn scroll_place(&self, cx: &mut TestAppContext) -> f64 {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| {
            editor.shown_file().unwrap().text.read(cx).scroll_y_f64()
        })
    }
}

#[gpui::test]
fn the_agents_line_shows_after_you_leave_yours_and_a_click_takes_it(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    repo.write_a_line("await sleep(200 * i)", cx);
    repo.pause(cx);
    assert!(repo.predictions().is_empty());
    repo.press("enter", cx);
    let asked = repo.predictions();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["line"], 2);
    assert_eq!(asked[0]["before"], "try {\n    push()");
    assert_eq!(asked[0]["after"], "    \n}\n");
    assert_eq!(repo.ghost(cx), None);
    repo.pause(cx);
    let shown = (2, format!("    {LINE}"), TAKE_WITH_A_CLICK.to_string());
    assert_eq!(repo.ghost(cx), Some(shown));
    repo.click(CHIP, cx);
    let taken = format!("try {{\n    push()\n    {LINE}\n    \n}}\n");
    assert_eq!(repo.text(cx).unwrap(), taken);
    assert_eq!(repo.ghost(cx), None);
    assert_eq!(repo.caret(cx), (2, 4 + LINE.len() as u32));
    repo.press("cmd-z", cx);
    let yours = taken.replace(LINE, "await sleep(200 * i)");
    assert_eq!(repo.text(cx).unwrap(), yours);
    repo.press("down", cx);
    repo.pause(cx);
    assert_eq!(repo.predictions().len(), 1);
}

#[gpui::test]
fn tab_takes_it_only_on_your_line(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    repo.write_a_line("await sleep(200)", cx);
    repo.press("enter", cx);
    repo.pause(cx);
    repo.press("tab", cx);
    assert!(
        repo.text(cx)
            .unwrap()
            .contains("await sleep(200)\n        \n")
    );
    assert!(repo.ghost(cx).is_some());
    repo.press("up", cx);
    let (_, _, chip) = repo.ghost(cx).unwrap();
    assert_eq!(chip, "claude-1 · Tab to take");
    repo.press("tab", cx);
    assert!(repo.text(cx).unwrap().contains(&format!("    {LINE}\n")));
    assert!(!repo.sees(CHIP, cx));
}

#[gpui::test]
fn esc_and_a_change_to_your_line_remove_it(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    repo.write_a_line("await sleep(200)", cx);
    repo.press("down", cx);
    repo.pause(cx);
    assert!(repo.sees(CHIP, cx));
    repo.press("escape", cx);
    assert!(!repo.sees(CHIP, cx));
    repo.press("up", cx);
    repo.type_text(";", cx);
    repo.press("down", cx);
    repo.pause(cx);
    assert_eq!(repo.predictions().len(), 2);
    assert!(repo.sees(CHIP, cx));
    repo.press("up", cx);
    repo.type_text(" ", cx);
    assert!(!repo.sees(CHIP, cx));
}

#[gpui::test]
fn it_follows_your_line_when_you_type_above_it(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    repo.write_a_line("await sleep(200)", cx);
    repo.press("down", cx);
    repo.pause(cx);
    repo.press("cmd-up enter", cx);
    let (place, _, _) = repo.ghost(cx).unwrap();
    assert_eq!(place, 3);
    assert!(repo.sees(CHIP, cx));
}

#[gpui::test]
fn a_late_answer_for_a_line_you_changed_is_dropped(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    repo.write_a_line("await sleep(200)", cx);
    repo.press("down up", cx);
    repo.type_text(";", cx);
    repo.pause(cx);
    assert_eq!(repo.predictions().len(), 1);
    assert_eq!(repo.ghost(cx), None);
}

#[gpui::test]
fn the_same_line_has_nothing_to_take(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    repo.write_a_line("await sleep( backoff(i) )", cx);
    repo.press("down", cx);
    repo.pause(cx);
    let (_, _, chip) = repo.ghost(cx).unwrap();
    assert_eq!(chip, "Same as claude-1's");
    let before = repo.text(cx);
    repo.click(CHIP, cx);
    assert_eq!(repo.text(cx), before);
}

#[gpui::test]
fn it_asks_for_no_other_edit(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    repo.press("cmd-up down down up", cx);
    repo.press("cmd-right enter enter", cx);
    repo.type_text("});", cx);
    repo.press("down", cx);
    repo.type_text("x", cx);
    repo.press("backspace up", cx);
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
        "one()\ntwo()\n".to_string(),
    ));
    repo.press("cmd-v up up", cx);
    repo.pause(cx);
    assert!(repo.predictions().is_empty(), "{:?}", repo.predictions());
}

#[gpui::test]
fn it_never_asks_when_it_is_off_or_in_markdown(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    assert_eq!(repo.ghost_status(cx).unwrap(), "Ghost prediction on");
    let takod = &repo.harness.takod;
    let off = json!({"ghost_prediction": "off"});
    takod.set_settings_file(off.as_object().unwrap().clone());
    let changed = json!({"keys": [["ghost_prediction"]]});
    takod.notify_app(method::SETTINGS_CHANGED, Some(changed));
    cx.run_until_parked();
    assert_eq!(repo.ghost_status(cx).unwrap(), "Ghost prediction off");
    repo.write_a_line("await sleep(200)", cx);
    repo.press("down", cx);
    fs::write(repo.file("notes.md"), "# Notes\n").unwrap();
    repo.open_path(repo.file("notes.md"), cx);
    assert_eq!(repo.ghost_status(cx), None);
    repo.pause(cx);
    assert!(repo.predictions().is_empty());
}

#[gpui::test]
fn after_three_failures_it_stops_until_you_open_another_file(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    let failed = RpcError::internal("Claude Code didn't answer in 30 seconds");
    repo.harness.takod.fail_with(ASK, failed);
    let write = |text: &str, cx: &mut TestAppContext| {
        repo.write_a_line(text, cx);
        repo.press("down", cx);
        repo.pause(cx);
    };
    write("one()", cx);
    let status = repo.ghost_status(cx).unwrap();
    assert_eq!(
        status,
        "No ghost prediction: Claude Code didn't answer in 30 seconds"
    );
    write("two()", cx);
    write("three()", cx);
    let status = repo.ghost_status(cx).unwrap();
    assert_eq!(
        status,
        "Ghost prediction stopped until you open another file"
    );
    write("four()", cx);
    assert_eq!(repo.predictions().len(), 3);
    repo.open_path(repo.file(TIME), cx);
    assert_eq!(repo.ghost_status(cx).unwrap(), "Ghost prediction on");
}

#[gpui::test]
fn a_file_no_agent_may_read_says_so(cx: &mut TestAppContext) {
    let repo = Repo::predicting(json!({"state": "not_in_this_file"}), cx);
    for text in ["one()", "two()"] {
        repo.write_a_line(text, cx);
        repo.press("down", cx);
        repo.pause(cx);
    }
    assert_eq!(repo.predictions().len(), 1);
    let status = repo.ghost_status(cx).unwrap();
    assert_eq!(status, "No ghost prediction in this file");
}

#[gpui::test]
fn the_text_under_your_eyes_stays_where_it_is(cx: &mut TestAppContext) {
    let repo = Repo::predicting(line(LINE), cx);
    let long: String = (0..200).map(|number| format!("call{number}()\n")).collect();
    fs::write(repo.file("lib/long.ts"), long).unwrap();
    repo.open_path(repo.file("lib/long.ts"), cx);
    repo.press("cmd-down up up up up", cx);
    repo.type_text("more();", cx);
    repo.press("down", cx);
    let before = repo.scroll_place(cx);
    assert!(before < -22.);
    repo.pause(cx);
    assert!(repo.sees(CHIP, cx));
    assert_eq!(repo.scroll_place(cx), before - 22.);
    repo.press("escape", cx);
    assert_eq!(repo.scroll_place(cx), before);
}
