use std::time::Duration;

use gpui::{Context, Modifiers};
use gpui_component::input::EditorState;

use super::*;

const README: &str = "README.md";
const ROW: f64 = 22.;
const LINKS: &str = "\
[site](https://example.com/link)
<https://example.com/auto>
<a href=\"https://example.com/tag\">run</a>
";

fn long_lines(numbers: std::ops::Range<usize>) -> String {
    let words = "has many words ".repeat(40);
    numbers
        .map(|number| format!("Line {number} {words}\n"))
        .collect()
}

impl Repo {
    fn with_a_readme(text: &str, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::open(&[(README, None)], cx);
        fs::write(repo.file(README), text).unwrap();
        repo.click("path-0-0", cx);
        repo
    }

    fn state<T>(
        &self,
        cx: &mut TestAppContext,
        change: impl FnOnce(&mut EditorState, &mut Context<EditorState>) -> T,
    ) -> T {
        let editor = self.editor(cx);
        let state = cx.read_entity(&editor, |editor, _| {
            editor.shown_file().expect("no file is open").text.clone()
        });
        let result = cx.update_entity(&state, change);
        cx.run_until_parked();
        result
    }

    fn rows(&self, cx: &mut TestAppContext) -> usize {
        self.state(cx, |state, _| state.display_map().wrap_row_count())
    }

    fn line_at_the_top(&self, cx: &mut TestAppContext) -> String {
        self.state(cx, |state, _| {
            let row = (-state.scroll_y_f64() / ROW) as usize;
            let line = state.display_map().display_row_to_buffer_line(row);
            let text = state.text().to_string();
            let words = text.lines().nth(line).unwrap_or_default().split(' ');
            words.take(2).collect::<Vec<_>>().join(" ")
        })
    }

    fn click_on(&self, text: &str, modifiers: Modifiers, cx: &mut TestAppContext) {
        let place = self.state(cx, |state, _| {
            let start = state.text().to_string().find(text).expect("no such text");
            let bounds = state.range_to_bounds(&(start + 1..start + 2));
            bounds.expect("the text is off the screen").center()
        });
        let mut window = VisualTestContext::from_window(self.harness.window(cx).into(), cx);
        window.simulate_mouse_move(place, None, modifiers);
        window.simulate_click(place, modifiers);
        cx.run_until_parked();
    }
}

#[gpui::test]
fn wrapped_lines_on_screen_stay_when_the_file_changes(cx: &mut TestAppContext) {
    let repo = Repo::with_a_readme(&long_lines(0..100), cx);
    let halfway = (repo.rows(cx) / 2) as f64 * ROW;
    repo.state(cx, |state, cx| state.set_scroll_y_f64(-halfway, cx));
    let top = repo.line_at_the_top(cx);
    let change_to = |text: String, cx: &mut TestAppContext| {
        fs::write(repo.file(README), &text).unwrap();
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(repo.text(cx), Some(text));
    };
    let below = format!("{}{}", long_lines(0..60), long_lines(200..240));
    change_to(below.clone(), cx);
    assert_eq!(repo.line_at_the_top(cx), top);
    change_to(format!("{}{below}", long_lines(300..305)), cx);
    assert_eq!(repo.line_at_the_top(cx), top);
}

#[gpui::test]
fn a_link_in_a_markdown_file_stays_text(cx: &mut TestAppContext) {
    let repo = Repo::with_a_readme(LINKS, cx);
    for text in ["site", "example.com/link", "example.com/auto", "run"] {
        for modifiers in [Modifiers::default(), Modifiers::command()] {
            repo.click_on(text, modifiers, cx);
        }
    }
    assert_eq!(cx.opened_url(), None);
    assert_eq!(repo.text(cx).as_deref(), Some(LINKS));
}
