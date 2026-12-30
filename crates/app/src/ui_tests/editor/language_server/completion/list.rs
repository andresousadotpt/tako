use gpui::{MouseButton, ScrollDelta, ScrollEvent, point, px, size};

use super::*;
use crate::ui_tests::voiceover::{has_the_focus, says, tree, turn_on};

const LIST: &str = "completion-list";
const DOCS_OF_A_ROW: &str = "completion-docs";
const SECOND_ROW: &str = "completion-row-1";
const TEXT_STARTS_AT: Pixels = px(13.);
const FROM_THE_EDGE: Pixels = px(8.);
const WIDTH: Pixels = px(320.);

impl Repo {
    fn after(before: &str, cx: &mut TestAppContext) -> Repo {
        let repo = Repo::at_the_end_of("typescript", "running", cx);
        repo.press("escape", cx);
        repo.type_text(before, cx);
        repo.finds_names_after(before, &["wait", "window"]);
        repo
    }

    fn finds_names_after(&self, before: &str, labels: &[&str]) {
        let start = before.len() as u32;
        let rows = labels.iter().map(|label| {
            let mut row = row(label, None, start + 1);
            row.span.start.column = start;
            row
        });
        let learned = labels.iter().map(|label| docs(label));
        let takod = &self.harness.takod;
        takod.set_completion(rows.collect(), learned.collect());
    }

    fn resize_to(&self, width: f32, height: f32, cx: &mut TestAppContext) {
        self.mouse(cx, |window| {
            window.simulate_resize(size(px(width), px(height)))
        });
    }

    fn bounds(&self, selector: &'static str, cx: &mut TestAppContext) -> Bounds<Pixels> {
        let window = self.harness.window(cx).into();
        let shown = VisualTestContext::from_window(window, cx).debug_bounds(selector);
        shown.unwrap_or_else(|| panic!("nothing on screen is named {selector}"))
    }

    fn scroll_over(&self, place: Point<Pixels>, down: f32, cx: &mut TestAppContext) {
        self.mouse(cx, |window| {
            window.simulate_event(ScrollEvent {
                position: place,
                delta: ScrollDelta::Pixels(point(px(0.), px(-down))),
                ..ScrollEvent::default()
            })
        });
    }

    fn picked(&self, cx: &mut TestAppContext) -> Option<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| editor.picked_name(cx))
    }

    fn word(&self, text: &str, cx: &mut TestAppContext) -> Bounds<Pixels> {
        let start = self.text(cx).unwrap().rfind(text).unwrap();
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| {
            let state = editor.shown_file().unwrap().text.read(cx);
            state.range_to_bounds(&(start..start + 1)).unwrap()
        })
    }
}

fn numbered(count: usize) -> Vec<String> {
    (0..count).map(|number| format!("w{number}")).collect()
}

#[gpui::test]
fn the_names_are_in_line_with_the_word_and_stay_there(cx: &mut TestAppContext) {
    let repo = Repo::after("a.b ", cx);
    repo.type_and_wait("w", cx);
    let (list, word) = (repo.bounds(LIST, cx), repo.word("w", cx));
    assert!((list.left() + TEXT_STARTS_AT - word.left()).abs() < px(1.));
    assert!(list.top() > word.bottom() && list.top() - word.bottom() < px(5.));
    assert_eq!(list.size, size(WIDTH, px(60.)));
    repo.type_text("a", cx);
    assert_eq!(repo.bounds(LIST, cx).left(), list.left());
}

#[gpui::test]
fn voiceover_hears_the_picked_name_and_stays_in_the_text(cx: &mut TestAppContext) {
    let repo = Repo::after("a.b ", cx);
    turn_on(&repo.harness, cx);
    repo.type_and_wait("w", cx);
    let shown = tree(&repo.harness, cx);
    assert!(says(&shown, "Status", "wait"), "{shown}");
    assert_eq!(has_the_focus(&shown)["role"], "MultilineTextInput");
    repo.press("down", cx);
    let shown = tree(&repo.harness, cx);
    assert!(says(&shown, "Status", "window"), "{shown}");
}

#[gpui::test]
fn near_the_right_edge_the_list_moves_left_and_keeps_its_width(cx: &mut TestAppContext) {
    let before = "x ".repeat(30);
    let repo = Repo::after(&before, cx);
    repo.type_and_wait("w", cx);
    let word = repo.word("w", cx);
    let window_width = word.right() + px(40.);
    repo.resize_to(f32::from(window_width), 900., cx);
    let word = repo.word("w", cx);
    let list = repo.bounds(LIST, cx);
    let docs = repo.bounds(DOCS_OF_A_ROW, cx);
    assert_eq!(list.size.width, WIDTH);
    assert_eq!(list.right(), window_width - FROM_THE_EDGE);
    assert!(list.left() + TEXT_STARTS_AT < word.left());
    assert_eq!((docs.left(), docs.size.width), (list.left(), WIDTH));
    assert_eq!(docs.top(), list.bottom() + px(4.));
}

#[gpui::test]
fn docs_go_beside_the_list_when_both_fit(cx: &mut TestAppContext) {
    let repo = Repo::after("", cx);
    repo.resize_to(1_800., 900., cx);
    repo.type_and_wait("w", cx);
    let (list, docs) = (repo.bounds(LIST, cx), repo.bounds(DOCS_OF_A_ROW, cx));
    assert_eq!(docs.origin, point(list.right() + px(4.), list.top()));
    assert_eq!(docs.size.width, WIDTH);
}

#[gpui::test]
fn near_the_bottom_the_list_goes_above_the_line(cx: &mut TestAppContext) {
    let repo = Repo::after("", cx);
    repo.type_and_wait("w", cx);
    let word = repo.word("w", cx);
    let height = f32::from(word.bottom()) + 60.;
    for (width, docs_are_beside) in [(1_800., true), (1_200., false)] {
        repo.resize_to(width, height, cx);
        let (list, docs) = (repo.bounds(LIST, cx), repo.bounds(DOCS_OF_A_ROW, cx));
        let word = repo.word("w", cx);
        assert!(list.bottom() < word.top(), "{width}");
        assert!(word.top() - list.bottom() < px(7.), "{width}");
        if docs_are_beside {
            assert_eq!(docs.bottom(), list.bottom());
        } else {
            assert_eq!(docs.bottom() + px(4.), list.top());
        }
    }
}

#[gpui::test]
fn a_click_takes_a_row_and_your_caret_stays_in_the_text(cx: &mut TestAppContext) {
    let repo = Repo::after("", cx);
    repo.type_and_wait("w", cx);
    repo.click(SECOND_ROW, cx);
    assert_eq!(repo.last_line(cx), "window");
    assert_eq!(repo.list_of_names(cx), None);
    repo.type_text("(", cx);
    assert!(repo.last_line(cx).starts_with("window("));
}

#[gpui::test]
fn a_click_outside_closes_the_list_and_takes_nothing(cx: &mut TestAppContext) {
    let repo = Repo::after("", cx);
    repo.type_and_wait("w", cx);
    let word = repo.word("w", cx);
    let end = point(word.right() + px(1.), word.center().y);
    repo.mouse(cx, |window| {
        window.simulate_click(end, Modifiers::default())
    });
    assert_eq!(repo.list_of_names(cx), None);
    assert!(!repo.sees(LIST, cx));
    assert_eq!(repo.last_line(cx), "w");
}

#[gpui::test]
fn a_long_list_scrolls_with_the_mouse_and_with_the_arrows(cx: &mut TestAppContext) {
    let repo = Repo::after("", cx);
    let names = numbered(20);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    repo.finds_names_after("", &names);
    repo.type_and_wait("w", cx);
    let list = repo.bounds(LIST, cx);
    assert_eq!(list.size.height, px(242.));
    let is_inside = |row: Bounds<Pixels>| row.top() >= list.top() && row.bottom() <= list.bottom();
    assert!(!repo.sees("completion-row-12", cx));
    repo.scroll_over(list.center(), 120., cx);
    assert!(is_inside(repo.bounds("completion-row-12", cx)));
    assert_eq!(repo.picked(cx).as_deref(), Some("w0"));
    repo.press("down", cx);
    assert!(is_inside(repo.bounds(SECOND_ROW, cx)));
    repo.press("up up", cx);
    assert_eq!(repo.picked(cx).as_deref(), Some("w19"));
    assert!(is_inside(repo.bounds("completion-row-19", cx)));
    repo.press("enter", cx);
    assert_eq!(repo.last_line(cx), "w19");
}

fn on_the_first_of_many_lines(names: &[&str], cx: &mut TestAppContext) -> Repo {
    let repo = Repo::after("", cx);
    repo.type_text(&"\n".repeat(80), cx);
    repo.press("cmd-up", cx);
    let place = |column| TextPlace { line: 0, column };
    let rows = names.iter().map(|name| {
        let mut found = row(name, None, 0);
        found.span = TextSpan {
            start: place(0),
            end: place(1),
        };
        found
    });
    let takod = &repo.harness.takod;
    takod.set_completion(rows.collect(), Vec::new());
    repo.type_and_wait("  w", cx);
    repo.press_and_wait("ctrl-space", cx);
    repo
}

#[gpui::test]
fn the_list_follows_the_text_you_scroll_and_hides_with_your_line(cx: &mut TestAppContext) {
    let repo = on_the_first_of_many_lines(&["wait"], cx);
    let list = repo.bounds(LIST, cx);
    let away = point(list.right() + px(20.), list.bottom() + px(20.));
    repo.scroll_over(away, 10., cx);
    let moved = list.top() - repo.bounds(LIST, cx).top();
    assert_eq!(moved, px(10.));
    repo.scroll_over(away, 6., cx);
    assert!(!repo.sees(LIST, cx));
    let before = repo.text(cx).unwrap();
    repo.press("enter", cx);
    assert_eq!(repo.text(cx).unwrap().len(), before.len() + 1 + 2);
}

#[gpui::test]
fn scrolling_over_the_list_leaves_the_text_alone(cx: &mut TestAppContext) {
    let names = numbered(20);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let repo = on_the_first_of_many_lines(&names, cx);
    let list = repo.bounds(LIST, cx);
    for _ in 0..3 {
        repo.scroll_over(list.center(), 200., cx);
        assert_eq!(repo.bounds(LIST, cx), list);
    }
}

#[gpui::test]
fn a_late_answer_keeps_the_row_you_moved_to(cx: &mut TestAppContext) {
    let repo = Repo::after("", cx);
    repo.finds_names(&["width", "window"], 1);
    repo.type_and_wait("w", cx);
    let window = repo.harness.window(cx);
    cx.simulate_keystrokes(window.into(), "i");
    cx.simulate_keystrokes(window.into(), "down");
    assert_eq!(repo.picked(cx).as_deref(), Some("window"));
    repo.finds_names(&["wife", "wild"], 2);
    repo.wait_for_the_answers(cx);
    assert_eq!(repo.picked(cx).as_deref(), Some("window"));
    repo.press("tab", cx);
    assert_eq!(repo.last_line(cx), "window");
}

#[gpui::test]
fn the_signature_card_and_the_list_have_their_own_side_and_esc(cx: &mut TestAppContext) {
    let repo = Repo::after("push(", cx);
    let label = "push(batch: Batch): void";
    let batch = LineSpan { start: 5, end: 17 };
    let signature = tako_protocol::language_server::Signature {
        label: label.to_string(),
        parameters: vec![batch],
        active: Some(0),
        docs: None,
    };
    repo.harness.takod.set_signature(Some(signature));
    repo.press_and_wait("shift-cmd-space", cx);
    repo.type_and_wait("w", cx);
    let word = repo.word("w", cx);
    assert!(repo.bounds("signature-card", cx).bottom() < word.top());
    assert!(repo.bounds(LIST, cx).top() > word.bottom());
    repo.resize_to(1_800., f32::from(word.bottom()) + 60., cx);
    let word = repo.word("w", cx);
    assert!(repo.bounds("signature-card", cx).top() > word.bottom());
    assert!(repo.bounds(LIST, cx).bottom() < word.top());
    repo.press("escape", cx);
    assert!(!repo.sees(LIST, cx) && repo.sees("signature-card", cx));
    repo.press("escape", cx);
    assert!(!repo.sees("signature-card", cx));
}

const A_LINK: &str = "[guide](https://example.com/guide)";
const ON_THE_FIRST_LINE: (f32, f32) = (20., 20.);

fn with_docs(text: &str, width: f32, cx: &mut TestAppContext) -> Repo {
    let repo = Repo::after("", cx);
    repo.resize_to(width, 900., cx);
    let rows = vec![row("wait", None, 1), row("window", None, 1)];
    let shown = CompletionRowDocs {
        docs: Some(text.to_string()),
        ..CompletionRowDocs::default()
    };
    let takod = &repo.harness.takod;
    takod.set_completion(rows, vec![shown.clone(), shown]);
    repo.type_and_wait("w", cx);
    repo
}

impl Repo {
    fn on_the_docs(&self, cx: &mut TestAppContext) -> Point<Pixels> {
        let (x, y) = ON_THE_FIRST_LINE;
        self.bounds(DOCS_OF_A_ROW, cx).origin + point(px(x), px(y))
    }

    fn click_the_docs(&self, cx: &mut TestAppContext) {
        let place = self.on_the_docs(cx);
        self.mouse(cx, |window| {
            window.simulate_click(place, Modifiers::default())
        });
    }

    fn drag(&self, from: Point<Pixels>, to: Point<Pixels>, cx: &mut TestAppContext) {
        self.mouse(cx, |window| {
            let (left, none) = (MouseButton::Left, Modifiers::default());
            window.simulate_mouse_down(from, left, none);
            window.simulate_mouse_move(to, left, none);
            window.simulate_mouse_up(to, left, none);
        });
    }
}

#[gpui::test]
fn a_click_or_a_drag_on_the_docs_changes_nothing(cx: &mut TestAppContext) {
    for width in [1_800., 1_200.] {
        let repo = with_docs("Waits for the **server** to answer.", width, cx);
        let start = repo.on_the_docs(cx);
        repo.click_the_docs(cx);
        repo.drag(start, start + point(px(120.), px(0.)), cx);
        assert!(repo.sees(LIST, cx), "{width}");
        assert_eq!(repo.last_line(cx), "w");
        repo.type_text("i", cx);
        assert_eq!(repo.last_line(cx), "wi");
        assert!(repo.sees(LIST, cx), "{width}");
    }
}

#[gpui::test]
fn a_link_in_the_docs_opens_only_https_and_the_list_stays(cx: &mut TestAppContext) {
    let http = "[guide](http://example.com/guide)";
    for (link, opens) in [(http, None), (A_LINK, Some("https://example.com/guide"))] {
        let repo = with_docs(link, 1_800., cx);
        repo.click_the_docs(cx);
        assert_eq!(cx.opened_url().as_deref(), opens);
        assert!(repo.sees(LIST, cx));
        assert_eq!(repo.last_line(cx), "w");
    }
}

#[gpui::test]
fn long_code_in_the_docs_never_widens_the_box(cx: &mut TestAppContext) {
    let line = "let answer = wait_for_the_server(address, tries).await?; ".repeat(4);
    let code = format!("```rust\n{line}\n```");
    let repo = with_docs(&code, 1_800., cx);
    let (list, docs) = (repo.bounds(LIST, cx), repo.bounds(DOCS_OF_A_ROW, cx));
    assert_eq!(docs.size.width, WIDTH);
    assert_eq!(docs.origin, point(list.right() + px(4.), list.top()));
}

#[gpui::test]
fn long_docs_scroll_and_each_row_starts_at_the_top(cx: &mut TestAppContext) {
    let docs = format!("{A_LINK}\n\n{}", "Waits.\n\n".repeat(60));
    let repo = with_docs(&docs, 1_800., cx);
    let shown = repo.bounds(DOCS_OF_A_ROW, cx);
    assert_eq!(shown.size.height, px(240.));
    repo.scroll_over(shown.center(), 200., cx);
    repo.click_the_docs(cx);
    assert_eq!(cx.opened_url(), None);
    assert_eq!(repo.bounds(LIST, cx).top(), shown.top());
    repo.press("down", cx);
    repo.click_the_docs(cx);
    let opened = cx.opened_url();
    assert_eq!(opened.as_deref(), Some("https://example.com/guide"));
}
