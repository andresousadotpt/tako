use gpui::{ScrollDelta, ScrollEvent, point};

use super::*;

const COLORS: &str = method::LANGUAGE_SERVER_COLORS;
const HINTS: &str = method::LANGUAGE_SERVER_HINTS;
const LONG: &str = "lib/long.ts";

impl Repo {
    fn with_colors(setting: Value, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::with_a_server("typescript", "running", cx);
        repo.use_colors(setting, cx);
        repo.wait_for_colors(cx);
        repo
    }

    fn use_colors(&self, setting: Value, cx: &mut TestAppContext) {
        let settings = json!({"semantic_colors": setting});
        let takod = &self.harness.takod;
        takod.set_settings_file(settings.as_object().unwrap().clone());
        let changed = json!({"keys": [["semantic_colors"]]});
        takod.notify_app(method::SETTINGS_CHANGED, Some(changed));
        cx.run_until_parked();
    }

    fn wait_for_colors(&self, cx: &mut TestAppContext) {
        for _ in 0..6 {
            cx.executor().advance_clock(Duration::from_millis(50));
            cx.run_until_parked();
        }
    }

    fn colors_changed(&self, language: &str, cx: &mut TestAppContext) {
        let changed = json!({"worktree": self.worktree, "language": language});
        let takod = &self.harness.takod;
        takod.notify_app(method::LANGUAGE_SERVER_COLORS_CHANGED, Some(changed));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn colors_are_off_at_first_and_takod_hears_nothing(cx: &mut TestAppContext) {
    let repo = Repo::with_colors(Value::Null, cx);
    repo.type_text("x", cx);
    repo.colors_changed("typescript", cx);
    repo.wait_for_colors(cx);
    assert!(repo.sent(COLORS).is_empty());
}

#[gpui::test]
fn the_setting_asks_for_colors_and_not_for_hints(cx: &mut TestAppContext) {
    let repo = Repo::with_colors(json!("on"), cx);
    assert_eq!(repo.sent(COLORS).len(), 1);
    assert!(repo.sent(HINTS).is_empty());
    repo.use_colors(json!("off"), cx);
    repo.type_text("x", cx);
    repo.wait_for_colors(cx);
    assert_eq!(repo.sent(COLORS).len(), 1);
}

#[gpui::test]
fn a_screen_around_the_lines_you_see_is_asked_for_once_you_rest(cx: &mut TestAppContext) {
    let repo = Repo::with_colors(json!(true), cx);
    fs::write(repo.file(LONG), "let a = 1\n".repeat(2_000)).unwrap();
    repo.open_path(repo.file(LONG), cx);
    repo.wait_for_colors(cx);
    let before = repo.sent(COLORS).len();
    for _ in 0..20 {
        repo.mouse(cx, |window| {
            let position = window.debug_bounds("editor-text").unwrap().center();
            window.simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Lines(point(0., -20.)),
                ..Default::default()
            });
        });
        cx.executor().advance_clock(Duration::from_millis(16));
    }
    repo.wait_for_colors(cx);
    assert_eq!(repo.sent(COLORS).len(), before + 1);
    let lines = repo.sent(COLORS).pop().unwrap()["lines"].clone();
    let line = |end: &str| lines[end].as_u64().unwrap();
    let asked = line("last") - line("first") + 1;
    assert!((30..300).contains(&asked), "{asked}");
    assert_eq!(asked % 3, 0, "{asked}");
    assert!(line("first") > 0);
}

#[gpui::test]
fn colors_come_again_when_the_server_says_they_changed(cx: &mut TestAppContext) {
    let repo = Repo::with_colors(json!(true), cx);
    repo.colors_changed("rust", cx);
    repo.wait_for_colors(cx);
    assert_eq!(repo.sent(COLORS).len(), 1);
    for _ in 0..5 {
        repo.colors_changed("typescript", cx);
    }
    repo.wait_for_colors(cx);
    assert_eq!(repo.sent(COLORS).len(), 2);
}

#[gpui::test]
fn fast_typing_asks_once(cx: &mut TestAppContext) {
    let repo = Repo::with_colors(json!(true), cx);
    for _ in 0..10 {
        repo.type_text("x", cx);
        cx.executor().advance_clock(Duration::from_millis(60));
        repo.colors_changed("typescript", cx);
    }
    repo.wait_for_colors(cx);
    assert_eq!(repo.sent(COLORS).len(), 2);
}
