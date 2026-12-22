use std::ops::Range;

use gpui::{
    App, Bounds, Context, ElementInputHandler, Entity, EntityInputHandler, Pixels, Point,
    UTF16Selection, Window, point, px, size,
};
use tako_app::terminal::Command;
use tako_terminal::{Cell, KeyPress, Scroll};

use super::TerminalView;
use crate::parts::composed_text::{ComposedCells, ComposedText};
use crate::parts::terminal::{row_height, row_top};

#[derive(Default)]
pub struct Typing {
    pressed: Option<KeyPress>,
    composing: Option<Composing>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Composing {
    text: String,
    selected: Range<usize>,
}

pub struct PlacedText {
    text: ComposedText,
    row: Point<Pixels>,
    cursor: usize,
}

impl Typing {
    pub fn press(&mut self, press: KeyPress) {
        self.pressed = Some(press);
    }

    pub fn forget_the_key(&mut self) {
        self.pressed = None;
    }

    pub fn stop_composing(&mut self) {
        self.composing = None;
    }

    pub fn is_composing(&self) -> bool {
        self.composing.is_some()
    }

    fn compose(&mut self, text: &str, selected: Option<Range<usize>>) {
        self.pressed = None;
        self.composing = Composing::new(text, selected);
    }

    fn finish(&mut self, text: String) -> Option<Command> {
        let pressed = self.pressed.take();
        self.composing = None;
        if text.is_empty() {
            return None;
        }
        if text.contains(char::is_control) {
            let confirmed = false;
            return Some(Command::Paste { text, confirmed });
        }
        Some(match pressed {
            Some(press) => Command::Key(KeyPress {
                typed: Some(text),
                ..press
            }),
            None => Command::Text(text),
        })
    }
}

impl Composing {
    fn new(text: &str, selected: Option<Range<usize>>) -> Option<Composing> {
        let text = text.replace(char::is_control, " ");
        let length = text.encode_utf16().count();
        let selected = selected.unwrap_or(length..length);
        let end = selected.end.min(length);
        (length > 0).then_some(Composing {
            text,
            selected: selected.start.min(end)..end,
        })
    }

    fn length(&self) -> usize {
        self.text.encode_utf16().count()
    }

    fn bytes_before(&self, utf16: usize) -> usize {
        let mut passed = 0;
        self.text
            .chars()
            .take_while(|character| {
                passed += character.len_utf16();
                passed <= utf16
            })
            .map(char::len_utf8)
            .sum()
    }

    fn cursor(&self) -> usize {
        if self.selected.is_empty() {
            self.bytes_before(self.selected.end)
        } else {
            self.text.len()
        }
    }
}

impl PlacedText {
    pub fn paint(&self, window: &mut Window, cx: &mut App) {
        self.text.paint(self.row, self.cursor, window, cx);
    }
}

pub fn listen(
    view: Entity<TerminalView>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let (focus, takes_text) = {
        let view = view.read(cx);
        (view.focus.clone(), view.takes_text())
    };
    if takes_text {
        window.handle_input(&focus, ElementInputHandler::new(bounds, view), cx);
    }
}

impl TerminalView {
    pub(super) fn takes_text(&self) -> bool {
        self.live.is_some() && !self.is_muted && !self.has_ended
    }

    pub(super) fn placed_text(&self, window: &Window, cx: &App) -> Option<PlacedText> {
        let composing = self.typing.composing.as_ref()?;
        let (cell, columns) = self.typing_cell()?;
        let cells = ComposedCells::lay_out(&composing.text, cell.column, columns);
        let cell_width = self.grid.borrow().cell_width()?;
        Some(PlacedText {
            text: ComposedText::shape(&composing.text, cells, cell_width, window, cx),
            row: self.place_of(self.area?, 0, cell.row),
            cursor: composing.cursor(),
        })
    }

    fn typing_cell(&self) -> Option<(Cell, u16)> {
        let live = self.live.as_ref()?;
        live.read_screen(|screen| Some((screen.types_at?, screen.columns)))
    }

    fn place_of(&self, area: Bounds<Pixels>, column: u16, row: u16) -> Point<Pixels> {
        let left = self.grid.borrow().column_left(column);
        area.origin + point(px(left), px(row_top(row)))
    }

    fn show_the_cursor_now(&mut self, cx: &mut Context<TerminalView>) {
        self.blink = None;
        self.cursor_is_on = true;
        cx.notify();
    }
}

impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<TerminalView>,
    ) -> Option<String> {
        let composing = self.typing.composing.as_ref()?;
        let end = range.end.min(composing.length());
        let start = range.start.min(end);
        *adjusted = Some(start..end);
        let bytes = composing.bytes_before(start)..composing.bytes_before(end);
        Some(composing.text[bytes].to_string())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<TerminalView>,
    ) -> Option<UTF16Selection> {
        let composing = self.typing.composing.as_ref();
        Some(UTF16Selection {
            range: composing.map_or(0..0, |composing| composing.selected.clone()),
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _: &mut Window,
        _: &mut Context<TerminalView>,
    ) -> Option<Range<usize>> {
        let composing = self.typing.composing.as_ref()?;
        Some(0..composing.length())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<TerminalView>) {
        self.typing.stop_composing();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<TerminalView>,
    ) {
        if let Some(command) = self.typing.finish(text.to_string()) {
            self.send(command);
        }
        self.show_the_cursor_now(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<TerminalView>,
    ) {
        if !self.typing.is_composing() {
            self.send(Command::Scroll(Scroll::Bottom));
        }
        self.typing.compose(text, selected);
        self.show_the_cursor_now(cx);
        window.invalidate_character_coordinates();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        area: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<TerminalView>,
    ) -> Option<Bounds<Pixels>> {
        let (cell, columns) = self.typing_cell()?;
        let (start, end) =
            self.typing
                .composing
                .as_ref()
                .map_or((cell.column, cell.column + 1), |composing| {
                    let cells = ComposedCells::lay_out(&composing.text, cell.column, columns);
                    let column_of = |utf16| cells.column_in_row(composing.bytes_before(utf16));
                    (column_of(range.start), column_of(range.end))
                });
        let left = self.place_of(area, start, cell.row);
        let right = self.place_of(area, end.max(start), cell.row);
        Some(Bounds::new(left, size(right.x - left.x, row_height())))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<TerminalView>,
    ) -> Option<usize> {
        None
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<TerminalView>) -> bool {
        self.takes_text()
    }
}

#[cfg(test)]
mod tests {
    use tako_terminal::{Key, Modifiers};

    use super::*;

    fn press(typed: &str) -> KeyPress {
        KeyPress {
            key: Key::Character('a'),
            typed: Some(typed.to_string()),
            modifiers: Modifiers::default(),
            repeated: false,
        }
    }

    #[test]
    fn a_plain_key_keeps_its_key_and_types_what_macos_says() {
        let mut typing = Typing::default();
        typing.press(press("a"));
        let command = typing.finish("A".to_string());
        assert_eq!(command, Some(Command::Key(press("A"))));
    }

    #[test]
    fn composed_text_goes_as_text() {
        let mut typing = Typing::default();
        typing.press(press("´"));
        typing.compose("´", None);
        assert!(typing.is_composing());
        let command = typing.finish("é".to_string());
        assert_eq!(command, Some(Command::Text("é".to_string())));
        assert!(!typing.is_composing());
        assert_eq!(typing.finish(String::new()), None);
    }

    #[test]
    fn text_with_a_line_break_is_a_paste_that_can_need_an_answer() {
        let command = Typing::default().finish("rm -rf x\n".to_string());
        let expected = Command::Paste {
            text: "rm -rf x\n".to_string(),
            confirmed: false,
        };
        assert_eq!(command, Some(expected));
    }

    #[test]
    fn places_in_the_text_count_as_macos_counts() {
        let composing = Composing::new("a😀さ\n", Some(3..3)).unwrap();
        assert_eq!(composing.text, "a😀さ ");
        assert_eq!(composing.length(), 5);
        assert_eq!(composing.cursor(), "a😀".len());
        assert_eq!(composing.bytes_before(2), 1);
        assert_eq!(composing.bytes_before(99), composing.text.len());
    }

    #[test]
    fn the_cursor_is_at_the_end_while_a_part_is_selected() {
        let composing = Composing::new("さいし", Some(0..1)).unwrap();
        assert_eq!(composing.cursor(), "さいし".len());
    }

    #[test]
    fn a_wrong_selection_stays_inside_the_text() {
        let composing = Composing::new("さ", Some(7..9)).unwrap();
        assert_eq!(composing.selected, 1..1);
        assert_eq!(Composing::new("", Some(0..0)), None);
    }
}
