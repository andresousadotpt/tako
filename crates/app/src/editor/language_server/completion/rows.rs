use std::collections::HashMap;
use std::ops::Range;

use editor_lsp_types::{
    CompletionItem, CompletionTextEdit, Documentation, Range as ShownRange, TextEdit,
};
use gpui_component::Rope;
use tako_protocol::language_server::{CompletionRow, CompletionRowDocs, TextSpan};
use tako_protocol::name_match::match_name;

use super::room::{DocsGo, Room, shortened};
use crate::editor::language_server::places::position_of;

const LETTERS_BETWEEN: usize = 2;

pub struct Word<'a> {
    pub text: &'a Rope,
    pub typed: &'a str,
    pub grammar: &'a str,
    pub room: Room,
}

#[derive(Default)]
pub struct Rows {
    rows: Vec<CompletionRow>,
    typed_when_asked: String,
    docs: HashMap<String, CompletionRowDocs>,
}

impl Rows {
    pub fn found(&mut self, rows: Vec<CompletionRow>, typed: &str) {
        self.rows = rows;
        self.typed_when_asked = typed.to_string();
    }

    pub fn learned(&mut self, docs: Vec<CompletionRowDocs>) {
        let rows = self.rows.iter().zip(docs);
        self.docs.extend(rows.map(|(row, docs)| (key(row), docs)));
    }

    pub fn need_docs(&self) -> bool {
        let mut rows = self.rows.iter();
        rows.any(|row| !self.docs.contains_key(&key(row)))
    }

    pub fn change_nothing(&self, typed: &str) -> bool {
        self.rows.iter().all(|row| row.text == typed)
    }

    pub fn items(&self, word: &Word<'_>) -> Vec<CompletionItem> {
        let mut ranges: HashMap<(u32, u32), ShownRange> = HashMap::new();
        let matching = self
            .rows
            .iter()
            .filter(|row| self.is_new_for(word) || match_name(word.typed, &row.label).is_some());
        matching
            .map(|row| {
                let span = self.span_now(row.span, word.typed);
                let columns = (span.start.column, span.end.column);
                let range = *ranges.entry(columns).or_insert_with(|| ShownRange {
                    start: position_of(word.text, span.start),
                    end: position_of(word.text, span.end),
                });
                item(row, self.docs.get(&key(row)), range, word)
            })
            .collect()
    }

    fn is_new_for(&self, word: &Word<'_>) -> bool {
        self.typed_when_asked == word.typed
    }

    fn span_now(&self, mut span: TextSpan, typed: &str) -> TextSpan {
        let moved = typed.len() as i64 - self.typed_when_asked.len() as i64;
        let end = i64::from(span.end.column) + moved;
        span.end.column = u32::try_from(end).unwrap_or(span.start.column);
        span
    }
}

fn key(row: &CompletionRow) -> String {
    format!(
        "{} {} {}",
        row.label,
        row.text,
        row.detail.as_deref().unwrap_or_default()
    )
}

fn item(
    row: &CompletionRow,
    docs: Option<&CompletionRowDocs>,
    range: ShownRange,
    word: &Word<'_>,
) -> CompletionItem {
    let detail = row.detail.as_ref().or_else(|| docs?.detail.as_ref());
    let taken = row.label.chars().count() + LETTERS_BETWEEN;
    let room_for_detail = word.room.letters_in_a_row.saturating_sub(taken);
    CompletionItem {
        label: row.label.clone(),
        detail: detail.map(|detail| shortened(detail, room_for_detail)),
        documentation: docs
            .and_then(|docs| shown_docs(docs, word))
            .map(Documentation::String),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit {
            range,
            new_text: row.text.clone(),
        })),
        ..CompletionItem::default()
    }
}

fn shown_docs(docs: &CompletionRowDocs, word: &Word<'_>) -> Option<String> {
    let code = docs.code.as_deref();
    let text = docs.docs.as_deref();
    match word.room.docs_go {
        DocsGo::Beside => {
            let code = code.map(|code| format!("```{}\n{code}\n```", word.grammar));
            let parts: Vec<String> = code.into_iter().chain(text.map(str::to_string)).collect();
            (!parts.is_empty()).then(|| parts.join("\n\n"))
        }
        DocsGo::Under { letters } => text.map(|text| shortened(first_line(text), letters)),
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

pub fn matched_letters(typed: &str, item: &CompletionItem) -> Vec<Range<usize>> {
    let label = &item.label;
    let found = match_name(typed, label).map(|found| found.letters);
    let letters = found.unwrap_or_default().into_iter();
    letters
        .map(|start| {
            let letter = label[start..].chars().next();
            start..start + letter.map_or(0, char::len_utf8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use gpui::px;
    use tako_protocol::language_server::TextPlace;

    use super::*;

    const BESIDE: Room = Room {
        width: px(320.),
        docs_go: DocsGo::Beside,
        letters_in_a_row: 12,
    };
    const UNDER: Room = Room {
        docs_go: DocsGo::Under { letters: 7 },
        ..BESIDE
    };

    fn row(label: &str, detail: Option<&str>) -> CompletionRow {
        let place = |column| TextPlace { line: 0, column };
        CompletionRow {
            label: label.to_string(),
            detail: detail.map(str::to_string),
            span: TextSpan {
                start: place(3),
                end: place(4),
            },
            text: label.to_string(),
        }
    }

    fn word<'a>(text: &'a Rope, typed: &'a str, room: Room) -> Word<'a> {
        Word {
            text,
            typed,
            grammar: "typescript",
            room,
        }
    }

    fn docs(code: Option<&str>, docs: Option<&str>) -> CompletionRowDocs {
        CompletionRowDocs {
            detail: Some("number".to_string()),
            code: code.map(str::to_string),
            docs: docs.map(str::to_string),
        }
    }

    #[test]
    fn the_next_letter_narrows_the_rows_before_the_answer_comes() {
        let mut rows = Rows::default();
        rows.found(vec![row("width", None), row("while", None)], "w");
        let text = Rope::from("é wi");
        let items = rows.items(&word(&text, "wi", BESIDE));
        let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["width", "while"]);
        let items = rows.items(&word(&text, "wid", BESIDE));
        assert_eq!(items.len(), 1);
        let Some(CompletionTextEdit::Edit(edit)) = &items[0].text_edit else {
            panic!("a row has no edit");
        };
        assert_eq!(edit.range.start.character, 2);
    }

    #[test]
    fn a_row_replaces_what_you_typed_since_the_answer() {
        let mut rows = Rows::default();
        rows.found(vec![row("width", None)], "w");
        let text = Rope::from("é wid");
        let items = rows.items(&word(&text, "wid", BESIDE));
        let Some(CompletionTextEdit::Edit(edit)) = &items[0].text_edit else {
            panic!("a row has no edit");
        };
        let characters = (edit.range.start.character, edit.range.end.character);
        assert_eq!(characters, (2, 5));
    }

    #[test]
    fn docs_go_beside_the_list_or_on_one_line_under_it() {
        let mut rows = Rows::default();
        rows.found(vec![row("width", None), row("wide", Some("u8"))], "w");
        assert!(rows.need_docs());
        rows.learned(vec![
            docs(Some("const width: number"), Some("How wide.")),
            docs(None, None),
        ]);
        assert!(!rows.need_docs());
        let text = Rope::from("é w");
        let shown = |room| {
            let items = rows.items(&word(&text, "w", room));
            assert_eq!(items[0].detail.as_deref(), Some("numb…"));
            assert_eq!(items[1].detail.as_deref(), Some("u8"));
            assert_eq!(items[1].documentation, None);
            items[0].documentation.clone()
        };
        let beside = "```typescript\nconst width: number\n```\n\nHow wide.";
        let expected = |text: &str| Some(Documentation::String(text.to_string()));
        assert_eq!(shown(BESIDE), expected(beside));
        assert_eq!(shown(UNDER), expected("How wi…"));
    }

    #[test]
    fn a_word_you_finished_has_nothing_to_take() {
        let mut rows = Rows::default();
        rows.found(vec![row("width", None)], "width");
        assert!(rows.change_nothing("width"));
        rows.found(vec![row("width", None), row("widths", None)], "width");
        assert!(!rows.change_nothing("width"));
    }

    #[test]
    fn the_letters_you_typed_light_up() {
        let item = |label: &str| CompletionItem {
            label: label.to_string(),
            ..CompletionItem::default()
        };
        assert_eq!(matched_letters("fs", &item("from_secs")), [0..1, 5..6]);
        assert_eq!(matched_letters("ét", &item("été")), [0..2, 2..3]);
        assert!(matched_letters("z", &item("from_secs")).is_empty());
    }
}
