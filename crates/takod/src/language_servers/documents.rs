use std::sync::Arc;

use lsp_types::{Position, Range, TextDocumentContentChangeEvent};
use tako_protocol::language_server::{MAX_TEXT_BYTES, TextEdit, TextPlace, TextSpan};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub version: i32,
    pub text: Arc<str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadEdit {
    Version,
    Edits,
}

impl BadEdit {
    pub fn field(self) -> &'static str {
        match self {
            BadEdit::Version => "version",
            BadEdit::Edits => "edits",
        }
    }
}

impl Document {
    pub fn new(version: i32, text: String) -> Document {
        Document {
            version,
            text: Arc::from(text),
        }
    }

    pub fn edited(
        &self,
        version: i32,
        edits: &[TextEdit],
    ) -> Result<(Document, Vec<TextDocumentContentChangeEvent>), BadEdit> {
        if version <= self.version {
            return Err(BadEdit::Version);
        }
        let mut text = self.text.to_string();
        let mut changes = Vec::with_capacity(edits.len());
        for edit in edits {
            if text.get(edit.start..edit.old_end).is_none() {
                return Err(BadEdit::Edits);
            }
            changes.push(change(&text, edit));
            text.replace_range(edit.start..edit.old_end, &edit.text);
            if text.len() > MAX_TEXT_BYTES {
                return Err(BadEdit::Edits);
            }
        }
        Ok((Document::new(version, text), changes))
    }
}

fn change(text: &str, edit: &TextEdit) -> TextDocumentContentChangeEvent {
    let range = Range {
        start: position_of(text, edit.start),
        end: position_of(text, edit.old_end),
    };
    TextDocumentContentChangeEvent {
        range: Some(range),
        range_length: None,
        text: edit.text.clone(),
    }
}

fn position_of(text: &str, offset: usize) -> Position {
    let before = &text[..offset];
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    Position {
        line: small(before.matches('\n').count()),
        character: utf16_length(&before[line_start..]),
    }
}

pub struct Lines<'a>(Vec<&'a str>);

impl<'a> Lines<'a> {
    pub fn of(text: &'a str) -> Lines<'a> {
        Lines(text.split('\n').map(without_return).collect())
    }

    pub fn place(&self, position: Position) -> Option<TextPlace> {
        let line = self.0.get(position.line as usize)?;
        Some(TextPlace {
            line: position.line,
            column: small(byte_column(line, position.character)),
        })
    }

    pub fn end(&self) -> TextPlace {
        TextPlace {
            line: small(self.0.len().saturating_sub(1)),
            column: small(self.0.last().map_or(0, |line| line.len())),
        }
    }

    pub fn on_one_line(&self, span: TextSpan) -> Option<&'a str> {
        let line = self.0.get(span.start.line as usize)?;
        let is_on_one_line = span.start.line == span.end.line;
        is_on_one_line
            .then(|| line.get(span.start.column as usize..span.end.column as usize))
            .flatten()
    }
}

pub fn to_position(text: &str, place: TextPlace) -> Position {
    let line = line_of(text, place.line);
    let column = floor_char_boundary(line, place.column as usize);
    Position {
        line: place.line,
        character: utf16_length(&line[..column]),
    }
}

pub fn to_place(text: &str, position: Position) -> TextPlace {
    let line = line_of(text, position.line);
    TextPlace {
        line: position.line,
        column: small(byte_column(line, position.character)),
    }
}

pub fn byte_column(line: &str, utf16_units: u32) -> usize {
    let mut units = 0;
    line.char_indices()
        .find(|(_, character)| {
            units += small(character.len_utf16());
            units > utf16_units
        })
        .map_or(line.len(), |(column, _)| column)
}

pub fn line_start(text: &str, line: u32) -> usize {
    let lines = text.split_inclusive('\n').take(line as usize);
    lines.map(str::len).sum()
}

pub fn line_of(text: &str, line: u32) -> &str {
    without_return(text.split('\n').nth(line as usize).unwrap_or_default())
}

fn without_return(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

pub fn floor_char_boundary(line: &str, column: usize) -> usize {
    (0..=column.min(line.len()))
        .rev()
        .find(|column| line.is_char_boundary(*column))
        .unwrap_or_default()
}

fn utf16_length(text: &str) -> u32 {
    small(text.chars().map(char::len_utf16).sum())
}

pub fn small(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMOJI: &str = "let a = 1;\nlet é = \"🐙\"; b\n";

    fn place(line: u32, column: u32) -> TextPlace {
        TextPlace { line, column }
    }

    fn edit(start: usize, old_end: usize, text: &str) -> TextEdit {
        TextEdit {
            start,
            old_end,
            text: text.to_string(),
        }
    }

    fn text_after(document: &Document, edits: &[TextEdit]) -> Result<String, BadEdit> {
        let edited = document.edited(document.version + 1, edits)?;
        Ok(edited.0.text.to_string())
    }

    #[test]
    fn columns_change_between_bytes_and_utf16_units() {
        let bytes = u32::try_from("let é = \"🐙\"; ".len()).unwrap();
        for (byte, unit) in [(0, 0), (4, 4), (6, 5), (10, 9), (14, 11), (bytes, 14)] {
            assert_eq!(to_position(EMOJI, place(1, byte)), Position::new(1, unit));
            assert_eq!(to_place(EMOJI, Position::new(1, unit)), place(1, byte));
        }
    }

    #[test]
    fn a_column_inside_a_character_goes_to_its_start() {
        assert_eq!(to_position(EMOJI, place(1, 5)), Position::new(1, 4));
        assert_eq!(to_place(EMOJI, Position::new(1, 10)), place(1, 10));
    }

    #[test]
    fn a_column_past_the_end_goes_to_the_end_of_the_line() {
        assert_eq!(to_position("ab\r\nc", place(0, 9)), Position::new(0, 2));
        assert_eq!(to_place("ab\r\nc", Position::new(0, 9)), place(0, 2));
        assert_eq!(to_place("ab", Position::new(7, 9)), place(7, 0));
    }

    #[test]
    fn a_place_must_be_on_a_line_of_the_text() {
        let lines = Lines::of("a🐙b\r\nc");
        assert_eq!(lines.place(Position::new(0, 3)), Some(place(0, 5)));
        assert_eq!(lines.place(Position::new(1, 99)), Some(place(1, 1)));
        assert_eq!(lines.place(Position::new(2, 0)), None);
        assert_eq!(lines.end(), place(1, 1));
        assert_eq!(Lines::of("a\n").end(), place(1, 0));
        let text = |start, end| lines.on_one_line(TextSpan { start, end });
        assert_eq!(text(place(0, 1), place(0, 6)), Some("🐙b"));
        for (start, end) in [((0, 1), (0, 3)), ((0, 5), (0, 1)), ((0, 0), (1, 1))] {
            assert_eq!(text(place(start.0, start.1), place(end.0, end.1)), None);
        }
    }

    #[test]
    fn edits_apply_in_order_each_to_the_text_the_one_before_left() {
        let document = Document::new(1, EMOJI.to_string());
        let edits = [edit(0, 3, "const"), edit(6, 7, "🐙🐙"), edit(14, 14, "!")];
        let (after, changes) = document.edited(2, &edits).unwrap();
        assert_eq!(after.version, 2);
        assert!(after.text.starts_with("const 🐙🐙! = 1;\n"));
        let ranges: Vec<Range> = changes.iter().filter_map(|change| change.range).collect();
        let on_line = |start, end| Range::new(Position::new(0, start), Position::new(0, end));
        assert_eq!(ranges, [on_line(0, 3), on_line(6, 7), on_line(10, 10)]);
    }

    #[test]
    fn an_edit_over_lines_has_the_place_of_both_ends() {
        let document = Document::new(1, "one\ntwo\nthree".to_string());
        let (after, changes) = document.edited(2, &[edit(2, 9, "-")]).unwrap();
        assert_eq!(&*after.text, "on-hree");
        let expected = Range::new(Position::new(0, 2), Position::new(2, 1));
        assert_eq!(changes[0].range, Some(expected));
    }

    #[test]
    fn a_version_must_be_newer() {
        let document = Document::new(3, "a".to_string());
        assert_eq!(document.edited(3, &[]).unwrap_err(), BadEdit::Version);
    }

    #[test]
    fn an_edit_that_doesnt_fit_is_refused() {
        let document = Document::new(1, "é".to_string());
        for (start, end) in [(1, 2), (0, 3), (2, 0)] {
            assert_eq!(
                text_after(&document, &[edit(start, end, "")]),
                Err(BadEdit::Edits)
            );
        }
    }

    #[test]
    fn a_text_over_the_limit_is_refused() {
        let document = Document::new(1, "a".repeat(MAX_TEXT_BYTES));
        assert_eq!(
            text_after(&document, &[edit(0, 0, "a")]),
            Err(BadEdit::Edits)
        );
        assert!(text_after(&document, &[edit(0, 1, "b")]).is_ok());
    }
}
