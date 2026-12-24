use gpui::{ScrollDelta, ScrollEvent, point, px};
use tako_protocol::language_server::{Hint, HintKind};

use super::*;
use crate::ui_tests::editor::menu::right_click_in_the_text;

const HINTS: &str = method::LANGUAGE_SERVER_HINTS;
const SWITCH: &str = "editor-inlay-hints";
const LONG: &str = "lib/long.ts";

fn hint(line: u32, column: u32, text: &str, kind: HintKind) -> Hint {
    Hint {
        at: TextPlace { line, column },
        text: text.to_string(),
        kind,
    }
}

impl Repo {
    fn with_hints(setting: Value, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_server("typescript", "running", cx);
        let hints = vec![
            hint(0, 14, ": number", HintKind::Type),
            hint(2, 12, "ms: ", HintKind::ParameterName),
        ];
        repo.harness.takod.set_hints(hints);
        repo.use_hints(setting, cx);
        repo.wait_for_hints(cx);
        repo
    }

    fn use_hints(&self, setting: Value, cx: &mut TestAppContext) {
        let settings = json!({"inlay_hints": setting});
        let takod = &self.harness.takod;
        takod.set_settings_file(settings.as_object().unwrap().clone());
        let changed = json!({"keys": [["inlay_hints"]]});
        takod.notify_app(method::SETTINGS_CHANGED, Some(changed));
        cx.run_until_parked();
    }

    fn wait_for_hints(&self, cx: &mut TestAppContext) {
        for _ in 0..6 {
            cx.executor().advance_clock(Duration::from_millis(50));
            cx.run_until_parked();
        }
    }

    fn left_of(&self, text: &str, cx: &mut TestAppContext) -> Pixels {
        self.bounds_of(text, cx).left()
    }

    fn shows_hints(&self, cx: &mut TestAppContext) -> bool {
        let after_the_hint = self.left_of("200", cx);
        let before_the_hint = self.left_of("sleep(200", cx);
        after_the_hint - before_the_hint > self.width_of("sleep(", cx) + px(1.)
    }

    fn width_of(&self, text: &str, cx: &mut TestAppContext) -> Pixels {
        self.bounds_of("a", cx).size.width * text.len() as f32
    }

    fn hints_changed(&self, language: &str, cx: &mut TestAppContext) {
        let changed = json!({"worktree": self.worktree, "language": language});
        let takod = &self.harness.takod;
        takod.notify_app(method::LANGUAGE_SERVER_HINTS_CHANGED, Some(changed));
        cx.run_until_parked();
    }

    fn scroll(&self, lines: f32, cx: &mut TestAppContext) {
        self.mouse(cx, |window| {
            let position = window.debug_bounds("editor-text").unwrap().center();
            window.simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Lines(point(0., lines)),
                ..Default::default()
            });
        });
    }
}

#[gpui::test]
fn hints_are_off_at_first_and_takod_hears_nothing(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(Value::Null, cx);
    repo.type_text("x", cx);
    repo.scroll(-3., cx);
    repo.hints_changed("typescript", cx);
    repo.wait_for_hints(cx);
    assert!(!repo.shows_hints(cx));
    assert!(repo.sent(HINTS).is_empty());
}

#[gpui::test]
fn the_switch_in_the_menu_shows_and_hides_them_and_the_menu_stays(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(Value::Null, cx);
    right_click_in_the_text(&repo, cx);
    repo.click(SWITCH, cx);
    repo.wait_for_hints(cx);
    assert!(repo.sees("editor-menu", cx));
    assert!(repo.shows_hints(cx));
    assert_eq!(repo.sent(HINTS).len(), 1);
    repo.click("editor-inlay-hints-switch", cx);
    repo.wait_for_hints(cx);
    assert!(repo.sees("editor-menu", cx));
    assert!(!repo.shows_hints(cx));
    assert_eq!(repo.sent(HINTS).len(), 1);
    let writes = repo.harness.takod.settings_writes().into_iter();
    let writes: Vec<_> = writes
        .map(|write| (write.key, write.value, write.shown))
        .collect();
    let key = vec!["inlay_hints".to_string()];
    let expected = [
        (key.clone(), json!(true), Value::Null),
        (key, json!(false), json!(true)),
    ];
    assert_eq!(writes, expected);
}

#[gpui::test]
fn the_switch_is_gray_when_no_server_runs(cx: &mut TestAppContext) {
    let repo = Repo::with_a_server("typescript", "ask", cx);
    right_click_in_the_text(&repo, cx);
    repo.click(SWITCH, cx);
    repo.click("editor-inlay-hints-switch", cx);
    assert!(repo.harness.takod.settings_writes().is_empty());
    let why = repo.why_it_waits("Inlay hints", cx);
    assert_eq!(why.as_deref(), Some("No language server is running"));
}

#[gpui::test]
fn the_setting_and_the_palette_switch_them_too(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!("on"), cx);
    assert!(repo.shows_hints(cx));
    repo.use_hints(json!("off"), cx);
    repo.wait_for_hints(cx);
    assert!(!repo.shows_hints(cx));
    repo.type_in_the_palette("inlay hints", cx);
    repo.press("enter", cx);
    repo.wait_for_hints(cx);
    assert!(repo.shows_hints(cx));
}

#[gpui::test]
fn hints_are_in_no_text_you_copy_save_or_send(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    assert!(repo.shows_hints(cx));
    assert_eq!(repo.text(cx).as_deref(), Some(NET_TEXT));
    repo.press("cmd-a cmd-c", cx);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(NET_TEXT));

    repo.click_at("200", cx);
    repo.press("cmd-right left", cx);
    repo.type_text("0", cx);
    repo.press("cmd-s", cx);
    repo.wait_for_hints(cx);
    let after = NET_TEXT.replace("200", "2000");
    assert_eq!(repo.text(cx), Some(after.clone()));
    assert_eq!(fs::read_to_string(repo.file(NET)).unwrap(), after);
    let start = NET_TEXT.find("200").unwrap() + 3;
    let edit = &repo.sent(method::LANGUAGE_SERVER_EDIT)[0]["edits"];
    let typed = json!([{"start": start, "old_end": start, "text": "0"}]);
    assert_eq!(*edit, typed);

    repo.press("f12", cx);
    let asked = &repo.sent(method::LANGUAGE_SERVER_PLACES)[0]["at"];
    assert_eq!(*asked, json!({"line": 2, "column": 16}));
}

#[gpui::test]
fn an_edit_set_lands_in_the_right_place_with_hints(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    let place = |column| TextPlace { line: 2, column };
    let edit = tako_protocol::language_server::SpanEdit {
        span: tako_protocol::language_server::TextSpan {
            start: place(12),
            end: place(15),
        },
        text: "300".to_string(),
    };
    repo.harness.takod.set_made_edits(vec![edit]);
    repo.press("shift-alt-f", cx);
    repo.wait_for_hints(cx);
    assert_eq!(repo.text(cx), Some(NET_TEXT.replace("200", "300")));
    assert!(repo.left_of("300", cx) > repo.left_of("sleep(300", cx) + repo.width_of("sleep(", cx));
}

#[gpui::test]
fn only_the_lines_you_see_are_asked_for_once_you_rest(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    fs::write(repo.file(LONG), "let a = 1\n".repeat(2_000)).unwrap();
    repo.open_path(repo.file(LONG), cx);
    repo.wait_for_hints(cx);
    let before = repo.sent(HINTS).len();
    let first = repo.sent(HINTS).pop().unwrap()["lines"].clone();
    assert_eq!(first["first"], 0);
    let lines_in_view = first["last"].as_u64().unwrap();
    assert!((10..100).contains(&lines_in_view), "{lines_in_view}");
    for _ in 0..20 {
        repo.scroll(-10., cx);
        cx.executor().advance_clock(Duration::from_millis(16));
    }
    repo.wait_for_hints(cx);
    assert_eq!(repo.sent(HINTS).len(), before + 1);
    let lines = repo.sent(HINTS).pop().unwrap()["lines"].clone();
    let (first, last) = (
        lines["first"].as_u64().unwrap(),
        lines["last"].as_u64().unwrap(),
    );
    assert!(first > lines_in_view, "{first}");
    assert!(last - first <= lines_in_view + 1, "{first} to {last}");
}

#[gpui::test]
fn fast_typing_asks_once_and_a_change_the_edit_made_asks_nothing_more(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    let before = repo.sent(HINTS).len();
    for _ in 0..10 {
        repo.type_text("x", cx);
        cx.executor().advance_clock(Duration::from_millis(60));
        repo.hints_changed("typescript", cx);
    }
    repo.wait_for_hints(cx);
    assert_eq!(repo.sent(HINTS).len(), before + 1);
}

#[gpui::test]
fn hints_come_again_when_the_server_says_they_changed(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    assert_eq!(repo.sent(HINTS).len(), 1);
    repo.harness.takod.set_hints(Vec::new());
    repo.hints_changed("rust", cx);
    repo.wait_for_hints(cx);
    assert!(repo.shows_hints(cx));
    assert_eq!(repo.sent(HINTS).len(), 1);
    for _ in 0..5 {
        repo.hints_changed("typescript", cx);
    }
    repo.wait_for_hints(cx);
    assert!(!repo.shows_hints(cx));
    assert_eq!(repo.sent(HINTS).len(), 2);
}

#[gpui::test]
fn hints_never_wake_a_server_and_stay_while_it_starts(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    repo.server_is(repo.typescript_server("stopped"), cx);
    repo.scroll(-1., cx);
    repo.type_text("x", cx);
    repo.wait_for_hints(cx);
    assert!(repo.shows_hints(cx));
    assert_eq!(repo.sent(HINTS).len(), 1);
    repo.server_is(repo.typescript_server("running"), cx);
    repo.wait_for_hints(cx);
    assert_eq!(repo.sent(HINTS).len(), 2);
    repo.server_is(repo.typescript_server("off"), cx);
    repo.wait_for_hints(cx);
    assert!(!repo.shows_hints(cx));
    assert_eq!(repo.sent(HINTS).len(), 2);
}

#[gpui::test]
fn a_failed_or_old_answer_keeps_the_hints_you_see(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    let old = json!({"version": 0, "hints": []});
    repo.harness.takod.set_reply(HINTS, old);
    repo.hints_changed("typescript", cx);
    repo.wait_for_hints(cx);
    assert_eq!(repo.sent(HINTS).len(), 2);
    assert!(repo.shows_hints(cx));
    let error = RpcError::internal("The language server has no answer.");
    repo.harness.takod.fail_with(HINTS, error);
    repo.hints_changed("typescript", cx);
    repo.wait_for_hints(cx);
    assert_eq!(repo.sent(HINTS).len(), 3);
    assert!(repo.shows_hints(cx));
}

#[gpui::test]
fn a_file_you_come_back_to_asks_again(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    repo.open_path(repo.file(TIME), cx);
    repo.wait_for_hints(cx);
    repo.open_path(repo.file(NET), cx);
    repo.wait_for_hints(cx);
    let asked = repo.sent(HINTS).into_iter();
    let asked: Vec<_> = asked.map(|asked| asked["path"].clone()).collect();
    let files = [NET, TIME, NET].map(|path| json!(repo.file(path)));
    assert_eq!(asked, files);
}

#[gpui::test]
fn a_file_with_unsaved_text_asks_again_when_you_come_back(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    repo.type_text("x", cx);
    repo.wait_for_hints(cx);
    repo.open_path(repo.file(TIME), cx);
    repo.harness.takod.set_hints(Vec::new());
    repo.hints_changed("typescript", cx);
    repo.wait_for_hints(cx);
    repo.open_path(repo.file(NET), cx);
    repo.wait_for_hints(cx);
    assert!(!repo.shows_hints(cx));
}

#[gpui::test]
fn a_file_you_close_and_open_again_gets_its_hints(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    repo.press("cmd-w", cx);
    repo.open_path(repo.file(NET), cx);
    repo.wait_for_hints(cx);
    assert!(repo.shows_hints(cx));
    assert_eq!(repo.sent(HINTS).len(), 2);
}

#[gpui::test]
fn a_file_you_left_right_after_typing_asks_nothing(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    repo.type_text("x", cx);
    cx.executor().advance_clock(Duration::from_millis(60));
    repo.open_path(repo.file(TIME), cx);
    repo.wait_for_hints(cx);
    let asked = repo.sent(HINTS).into_iter();
    let asked: Vec<_> = asked.map(|asked| asked["path"].clone()).collect();
    assert_eq!(asked, [NET, TIME].map(|path| json!(repo.file(path))));
}

#[gpui::test]
fn a_change_your_edit_made_doesnt_delay_the_hints(cx: &mut TestAppContext) {
    let repo = Repo::with_hints(json!(true), cx);
    repo.type_text("x", cx);
    for _ in 0..5 {
        cx.executor().advance_clock(Duration::from_millis(20));
        repo.hints_changed("typescript", cx);
    }
    assert_eq!(repo.sent(HINTS).len(), 2);
}
