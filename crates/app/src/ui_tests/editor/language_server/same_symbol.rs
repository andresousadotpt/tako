use tako_protocol::language_server::TextSpan;

use super::*;

const SAME_SYMBOL: &str = method::LANGUAGE_SERVER_SAME_SYMBOL;
const BOTH: [&str; 2] = ["2 delay", "4 delay"];

fn span(line: u32, start: u32, end: u32) -> TextSpan {
    let place = |column| TextPlace { line, column };
    TextSpan {
        start: place(start),
        end: place(end),
    }
}

fn retry(state: &str, cx: &mut TestAppContext) -> Repo {
    let repo = Repo::with_a_server("rust", state, cx);
    let call = RETRY_TEXT.lines().nth(3).unwrap().find("delay").unwrap() as u32;
    let spans = vec![span(1, 3, 8), span(3, call, call + 5)];
    repo.harness.takod.set_same_symbol(spans);
    repo
}

impl Repo {
    fn lit(&self, cx: &mut TestAppContext) -> Vec<String> {
        let editor = self.editor(cx);
        cx.read_entity(&editor, |editor, cx| editor.same_symbol_text(cx))
    }

    fn caret_at(&self, line: u32, column: u32, cx: &mut TestAppContext) {
        let editor = self.editor(cx);
        let window = self.harness.window(cx);
        window
            .update(cx, |_, window, cx| {
                let text = editor.read(cx).shown_file().unwrap().text.clone();
                let position = Position::new(line, column);
                text.update(cx, |text, cx| {
                    text.set_cursor_position(position, window, cx)
                });
            })
            .unwrap();
        cx.run_until_parked();
    }

    fn your_caret_rests(&self, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
    }
}

#[gpui::test]
fn the_other_uses_light_up_when_your_caret_rests(cx: &mut TestAppContext) {
    let repo = retry("running", cx);
    repo.caret_at(1, 5, cx);
    assert_eq!(repo.sent(SAME_SYMBOL).len(), 0);
    repo.your_caret_rests(cx);
    assert_eq!(repo.lit(cx), BOTH);
    let asked = repo.sent(SAME_SYMBOL);
    assert_eq!(asked[0]["at"], json!({"line": 1, "column": 3}));
    repo.press("right", cx);
    assert_eq!(repo.lit(cx), BOTH);
    repo.your_caret_rests(cx);
    assert_eq!(repo.sent(SAME_SYMBOL).len(), 1);
    repo.press("up", cx);
    assert_eq!(repo.lit(cx), Vec::<String>::new());
}

#[gpui::test]
fn typing_turns_the_light_off(cx: &mut TestAppContext) {
    let repo = retry("running", cx);
    repo.caret_at(1, 5, cx);
    repo.your_caret_rests(cx);
    repo.type_text("x", cx);
    assert_eq!(repo.lit(cx), Vec::<String>::new());
}

#[gpui::test]
fn a_caret_that_moves_on_asks_nothing(cx: &mut TestAppContext) {
    let repo = retry("running", cx);
    repo.caret_at(1, 5, cx);
    cx.executor().advance_clock(Duration::from_millis(100));
    repo.caret_at(2, 1, cx);
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert_eq!(repo.sent(SAME_SYMBOL).len(), 0);
}

#[gpui::test]
fn a_keyword_and_a_bracket_are_no_names(cx: &mut TestAppContext) {
    let repo = retry("running", cx);
    for (line, column) in [(1, 1), (1, 12), (4, 1), (0, 5)] {
        repo.caret_at(line, column, cx);
        repo.your_caret_rests(cx);
    }
    assert_eq!(repo.sent(SAME_SYMBOL).len(), 0);
}

#[gpui::test]
fn a_name_with_no_other_use_stays_as_it_is(cx: &mut TestAppContext) {
    let repo = retry("running", cx);
    repo.harness.takod.set_same_symbol(vec![span(2, 3, 7)]);
    repo.caret_at(2, 4, cx);
    repo.your_caret_rests(cx);
    assert_eq!(repo.sent(SAME_SYMBOL).len(), 1);
    assert_eq!(repo.lit(cx), Vec::<String>::new());
}

#[gpui::test]
fn only_a_server_that_can_answer_is_asked(cx: &mut TestAppContext) {
    for state in ["ask", "off", "starting", "failed", "not_installed"] {
        let repo = retry(state, cx);
        repo.caret_at(1, 5, cx);
        repo.your_caret_rests(cx);
        assert_eq!(repo.sent(SAME_SYMBOL).len(), 0, "{state}");
    }
}
