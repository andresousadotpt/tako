use std::collections::HashMap;
use std::ops::Range;

use tako_protocol::language_server::{CompletionRow, CompletionRowDocs, SpanEdit, TextSpan};
use tako_protocol::name_match::match_name;

use crate::markdown::{first_part_without_marks, without_brackets_of_dead_links};
use crate::parts::completion_list::NameRow;

#[derive(Debug, PartialEq, Eq)]
pub enum Import {
    NotNeeded,
    Known(Vec<SpanEdit>),
    NotKnownYet,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Taken {
    pub name: SpanEdit,
    pub import: Import,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RowName(String);

#[derive(Default)]
pub struct Rows {
    rows: Vec<CompletionRow>,
    typed_when_asked: String,
    docs: HashMap<RowName, CompletionRowDocs>,
    matching: Vec<Matching>,
    picked: usize,
}

struct Matching {
    row: usize,
    lit: Vec<Range<usize>>,
}

impl Rows {
    pub fn found(&mut self, rows: Vec<CompletionRow>, typed: &str) {
        self.rows = rows;
        self.typed_when_asked = typed.to_string();
        self.narrow_to(typed);
    }

    pub fn names(&self) -> Vec<RowName> {
        self.rows.iter().map(name_of).collect()
    }

    pub fn learned(&mut self, docs: HashMap<RowName, CompletionRowDocs>) {
        self.docs.extend(docs);
    }

    pub fn need_docs(&self) -> bool {
        let mut rows = self.rows.iter();
        rows.any(|row| !self.docs.contains_key(&name_of(row)))
    }

    pub fn change_nothing(&self, typed: &str) -> bool {
        self.rows.iter().all(|row| row.text == typed)
    }

    pub fn narrow_to(&mut self, typed: &str) {
        let is_new = self.typed_when_asked == typed;
        let rows = self.rows.iter().enumerate();
        let matching = rows.filter_map(|(row, found)| {
            let lit = lit_letters(typed, &found.label);
            (is_new || lit.is_some()).then(|| Matching {
                row,
                lit: lit.unwrap_or_default(),
            })
        });
        self.matching = matching.collect();
        self.picked = 0;
    }

    pub fn len(&self) -> usize {
        self.matching.len()
    }

    pub fn is_empty(&self) -> bool {
        self.matching.is_empty()
    }

    pub fn picked(&self) -> usize {
        self.picked
    }

    pub fn move_by(&mut self, by: isize) {
        let count = self.len().max(1) as isize;
        self.picked = (self.picked as isize + by).rem_euclid(count) as usize;
    }

    pub fn row(&self, index: usize) -> Option<NameRow> {
        let row = self.found_at(index)?;
        let docs = || self.docs.get(&name_of(row));
        let detail = row.detail.as_ref().or_else(|| docs()?.detail.as_ref());
        Some(NameRow {
            name: row.label.clone().into(),
            lit: self.matching[index].lit.clone(),
            detail: detail.map(|detail| detail.clone().into()),
            is_picked: index == self.picked,
        })
    }

    pub fn docs_of_the_picked(&self) -> Option<&CompletionRowDocs> {
        self.docs.get(&name_of(self.found_at(self.picked)?))
    }

    pub fn docs_in_markdown(&self) -> Option<String> {
        let docs = self.docs_of_the_picked()?.docs.as_ref()?;
        Some(without_brackets_of_dead_links(docs))
    }

    pub fn docs_on_one_line(&self) -> Option<String> {
        let line = first_part_without_marks(&self.docs_in_markdown()?);
        (!line.is_empty()).then_some(line)
    }

    pub fn take(&self, index: usize, typed: &str) -> Option<Taken> {
        let row = self.found_at(index)?;
        let docs = self.docs.get(&name_of(row));
        let import = match docs.map(|docs| docs.import.clone()) {
            _ if !row.needs_import => Import::NotNeeded,
            Some(edits) => Import::Known(edits),
            None => Import::NotKnownYet,
        };
        let name = SpanEdit {
            span: self.span_now(row.span, typed),
            text: row.text.clone(),
        };
        Some(Taken { name, import })
    }

    pub fn name_at(&self, index: usize) -> Option<RowName> {
        self.found_at(index).map(name_of)
    }

    fn found_at(&self, index: usize) -> Option<&CompletionRow> {
        self.rows.get(self.matching.get(index)?.row)
    }

    fn span_now(&self, mut span: TextSpan, typed: &str) -> TextSpan {
        let moved = typed.len() as i64 - self.typed_when_asked.len() as i64;
        let end = i64::from(span.end.column) + moved;
        span.end.column = u32::try_from(end).unwrap_or(span.start.column);
        span
    }
}

fn name_of(row: &CompletionRow) -> RowName {
    let detail = row.detail.as_deref().unwrap_or_default();
    RowName(format!("{} {} {detail}", row.label, row.text))
}

fn lit_letters(typed: &str, name: &str) -> Option<Vec<Range<usize>>> {
    let letters = match_name(typed, name)?.letters.into_iter();
    let lit = letters.map(|start| {
        let letter = name[start..].chars().next();
        start..start + letter.map_or(0, char::len_utf8)
    });
    Some(lit.collect())
}

#[cfg(test)]
mod tests {
    use tako_protocol::language_server::TextPlace;

    use super::*;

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
            needs_import: false,
        }
    }

    fn found(labels: &[&str], typed: &str) -> Rows {
        let mut rows = Rows::default();
        let found = labels.iter().map(|label| row(label, None));
        rows.found(found.collect(), typed);
        rows
    }

    fn learned(rows: &mut Rows, docs: Vec<CompletionRowDocs>) {
        rows.learned(rows.names().into_iter().zip(docs).collect());
    }

    fn names(rows: &Rows) -> Vec<String> {
        let shown = (0..rows.len()).map(|index| rows.row(index).unwrap().name.to_string());
        shown.collect()
    }

    fn docs(docs: &str) -> CompletionRowDocs {
        CompletionRowDocs {
            detail: Some("number".to_string()),
            code: None,
            docs: Some(docs.to_string()),
            import: Vec::new(),
        }
    }

    #[test]
    fn the_next_letter_narrows_the_rows_before_the_answer_comes() {
        let mut rows = found(&["width", "while"], "w");
        assert_eq!(names(&rows), ["width", "while"]);
        rows.move_by(1);
        rows.narrow_to("wid");
        assert_eq!(names(&rows), ["width"]);
        assert_eq!(rows.picked(), 0);
        rows.narrow_to("wz");
        assert!(rows.is_empty());
    }

    #[test]
    fn a_new_answer_shows_every_row_even_one_that_doesnt_match() {
        let rows = found(&["width", "Element"], "w");
        assert_eq!(names(&rows), ["width", "Element"]);
        assert!(rows.row(1).unwrap().lit.is_empty());
    }

    #[test]
    fn a_row_replaces_what_you_typed_since_the_answer() {
        let rows = found(&["width"], "w");
        let taken = rows.take(0, "wid").unwrap();
        let span = taken.name.span;
        assert_eq!((span.start.column, span.end.column), (3, 6));
        assert_eq!(taken.name.text, "width");
        assert_eq!(taken.import, Import::NotNeeded);
        assert_eq!(rows.take(1, "wid"), None);
    }

    #[test]
    fn a_name_you_must_import_waits_for_its_docs() {
        let mut rows = Rows::default();
        let sleep = CompletionRow {
            needs_import: true,
            ..row("sleep", None)
        };
        rows.found(vec![row("slice", None), sleep], "sl");
        let import = |rows: &Rows| rows.take(1, "sl").unwrap().import;
        assert_eq!(import(&rows), Import::NotKnownYet);
        let edit = rows.take(1, "sl").unwrap().name;
        let known = CompletionRowDocs {
            import: vec![edit.clone()],
            ..docs("Waits.")
        };
        learned(&mut rows, vec![docs(""), known]);
        assert_eq!(import(&rows), Import::Known(vec![edit]));
    }

    #[test]
    fn the_arrows_go_around_the_ends() {
        let mut rows = found(&["a", "b", "c"], "");
        let mut after = |by| {
            rows.move_by(by);
            rows.picked()
        };
        assert_eq!([after(-1), after(1), after(1)], [2, 0, 1]);
        let mut none = Rows::default();
        none.move_by(1);
        assert_eq!(none.picked(), 0);
    }

    #[test]
    fn docs_that_come_later_keep_the_picked_row() {
        let mut rows = Rows::default();
        rows.found(vec![row("width", None), row("wide", Some("u8"))], "w");
        assert!(rows.need_docs());
        assert_eq!(rows.row(0).unwrap().detail, None);
        rows.move_by(1);
        learned(&mut rows, vec![docs("How wide."), docs("Is it wide?")]);
        assert!(!rows.need_docs());
        assert_eq!(rows.picked(), 1);
        let detail = |index| rows.row(index).unwrap().detail.unwrap();
        assert_eq!([detail(0), detail(1)], ["number", "u8"]);
        let shown = rows.docs_of_the_picked().unwrap().docs.as_deref();
        assert_eq!(shown, Some("Is it wide?"));
    }

    #[test]
    fn docs_on_one_line_have_no_marks() {
        let mut rows = found(&["wait", "wake"], "wa");
        let sleep = docs("Like [`sleep`](https://example.com) or [`Timer`].\n\nMore.");
        learned(&mut rows, vec![sleep, docs("")]);
        assert_eq!(
            rows.docs_on_one_line().as_deref(),
            Some("Like sleep or Timer.")
        );
        assert_eq!(
            rows.docs_in_markdown().as_deref(),
            Some("Like [`sleep`](https://example.com) or `Timer`.\n\nMore.")
        );
        rows.move_by(1);
        assert_eq!(rows.docs_on_one_line(), None);
    }

    #[test]
    fn a_word_you_finished_has_nothing_to_take() {
        assert!(found(&["width"], "width").change_nothing("width"));
        assert!(!found(&["width", "widths"], "width").change_nothing("width"));
    }

    #[test]
    fn the_letters_you_typed_light_up() {
        assert_eq!(lit_letters("fs", "from_secs").unwrap(), [0..1, 5..6]);
        assert_eq!(lit_letters("ét", "été").unwrap(), [0..2, 2..3]);
        assert_eq!(lit_letters("z", "from_secs"), None);
    }
}
