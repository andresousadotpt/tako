use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit, InsertTextFormat,
};
use tako_protocol::language_server::{CompletionRow, TextSpan};
use tako_protocol::name_match::{HowWell, is_part_of_a_word, match_name};

use super::kept::Word;
use crate::language_servers::answers::shortened;
use crate::language_servers::documents::to_place;

const LONGEST_LABEL: usize = 200;
const LONGEST_DETAIL: usize = 200;
const ARGUMENTS: char = '(';
const NEEDS_AN_IMPORT: &str = "autoImport";

#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub item: CompletionItem,
    label: String,
    filter: String,
    text: String,
    span: TextSpan,
}

pub fn names(answer: CompletionResponse, word: &Word) -> Vec<Name> {
    let items = match answer {
        CompletionResponse::Array(items) => items,
        CompletionResponse::List(list) => list.items,
    };
    items
        .into_iter()
        .filter_map(|item| name(item, word))
        .collect()
}

fn name(item: CompletionItem, word: &Word) -> Option<Name> {
    if is_more_than_a_name(&item) {
        return None;
    }
    let (span, text) = match &item.text_edit {
        Some(CompletionTextEdit::Edit(edit)) => (Some(edit.range), edit.new_text.clone()),
        Some(CompletionTextEdit::InsertAndReplace(edit)) => {
            (Some(edit.insert), edit.new_text.clone())
        }
        None => (None, item.insert_text.clone().unwrap_or(item.label.clone())),
    };
    let span = span.map_or(word.span(), |range| TextSpan {
        start: to_place(&word.text, range.start),
        end: to_place(&word.text, range.end),
    });
    let text = without_arguments(&item, text);
    let is_around_the_word = span.start <= word.span().start && word.at <= span.end;
    let is_on_the_line = span.start.line == word.at.line && span.end.line == word.at.line;
    if text.is_empty() || text.contains('\n') || !is_around_the_word || !is_on_the_line {
        return None;
    }
    let label = shortened(&item.label, LONGEST_LABEL);
    Some(Name {
        filter: filter(&item),
        label,
        text,
        span,
        item,
    })
}

fn is_more_than_a_name(item: &CompletionItem) -> bool {
    let is_a_snippet = item.kind == Some(CompletionItemKind::SNIPPET)
        || item.insert_text_format == Some(InsertTextFormat::SNIPPET);
    let edits_elsewhere = item
        .additional_text_edits
        .as_ref()
        .is_some_and(|edits| !edits.is_empty());
    let import = item
        .data
        .as_ref()
        .and_then(|data| data.get(NEEDS_AN_IMPORT));
    let needs_an_import = import.is_some_and(|import| !import.is_null());
    is_a_snippet || edits_elsewhere || needs_an_import
}

fn without_arguments(item: &CompletionItem, text: String) -> String {
    let is_called = matches!(
        item.kind,
        Some(
            CompletionItemKind::FUNCTION
                | CompletionItemKind::METHOD
                | CompletionItemKind::CONSTRUCTOR
        )
    );
    match text.split_once(ARGUMENTS) {
        Some((name, _)) if is_called => name.to_string(),
        _ => text,
    }
}

fn filter(item: &CompletionItem) -> String {
    let named = item.filter_text.as_deref().unwrap_or_default();
    let named = named.trim_start_matches(|character| !is_part_of_a_word(character));
    if named.is_empty() {
        item.label.clone()
    } else {
        named.to_string()
    }
}

pub fn best(names: &[Name], typed: &str, most: usize) -> Vec<usize> {
    let mut found: Vec<(HowWell, &str, usize)> = names
        .iter()
        .enumerate()
        .filter_map(|(index, name)| {
            let how_well = match_name(typed, &name.filter)?.how_well;
            Some((how_well, name.servers_order(), index))
        })
        .collect();
    found.sort();
    found.truncate(most);
    found.into_iter().map(|(_, _, index)| index).collect()
}

impl Name {
    fn servers_order(&self) -> &str {
        self.item.sort_text.as_deref().unwrap_or(&self.item.label)
    }

    pub fn row(&self, asked: &Word, now: &Word) -> CompletionRow {
        let mut span = self.span;
        let after_the_caret = span.end.column - asked.at.column;
        span.end.column = now.at.column + after_the_caret;
        CompletionRow {
            label: self.label.clone(),
            detail: self.detail(),
            span,
            text: self.text.clone(),
        }
    }

    fn detail(&self) -> Option<String> {
        let details = self.item.label_details.as_ref();
        let detail = self
            .item
            .detail
            .as_deref()
            .or_else(|| details?.description.as_deref())?;
        let on_one_line: Vec<&str> = detail.split_whitespace().collect();
        let detail = shortened(&on_one_line.join(" "), LONGEST_DETAIL);
        (!detail.is_empty()).then_some(detail)
    }
}

#[cfg(test)]
mod tests {
    use lsp_types::{Position, Range, TextEdit};
    use serde_json::json;
    use tako_protocol::language_server::{MAX_COMPLETION_ROWS, TextPlace};

    use super::*;
    use crate::language_servers::documents::small;

    fn word(text: &str) -> Word {
        let column = small(text.len());
        Word::new(text.into(), TextPlace { line: 0, column })
    }

    fn item(label: &str) -> CompletionItem {
        CompletionItem {
            label: label.to_string(),
            ..CompletionItem::default()
        }
    }

    fn sorted(label: &str, sort: &str) -> CompletionItem {
        CompletionItem {
            sort_text: Some(sort.to_string()),
            ..item(label)
        }
    }

    fn shown(items: Vec<CompletionItem>, text: &str) -> Vec<CompletionRow> {
        let word = word(text);
        let names = names(CompletionResponse::Array(items), &word);
        best(&names, word.typed(), MAX_COMPLETION_ROWS)
            .into_iter()
            .map(|index| names[index].row(&word, &word))
            .collect()
    }

    fn labels(items: Vec<CompletionItem>, text: &str) -> Vec<String> {
        let rows = shown(items, text).into_iter();
        rows.map(|row| row.label).collect()
    }

    #[test]
    fn names_rank_by_their_letters_and_then_by_the_servers_order() {
        let items = vec![
            item("nothing"),
            sorted("startWith", "0"),
            sorted("Width", "0"),
            sorted("withRetry", "2"),
            sorted("window", "1"),
            sorted("wi", "9"),
        ];
        let expected = ["wi", "window", "withRetry", "Width", "startWith"];
        assert_eq!(labels(items, "await wi"), expected);
    }

    #[test]
    fn at_most_fifty_rows_show() {
        let items = (0..400).map(|number| item(&format!("name{number:03}")));
        let labels = labels(items.collect(), "na");
        assert_eq!(labels.len(), MAX_COMPLETION_ROWS);
        assert_eq!(labels[0], "name000");
    }

    #[test]
    fn only_names_show() {
        let snippet = CompletionItem {
            kind: Some(CompletionItemKind::SNIPPET),
            ..item("fnmain")
        };
        let filled_in = CompletionItem {
            insert_text_format: Some(InsertTextFormat::SNIPPET),
            ..item("fnfill")
        };
        let lines = CompletionItem {
            insert_text: Some("fn a() {\n}".to_string()),
            ..item("fnlines")
        };
        let edit = TextEdit::new(Range::default(), "use std::fs;".to_string());
        let with_an_import = CompletionItem {
            additional_text_edits: Some(vec![edit]),
            ..item("fnimport")
        };
        let auto_import = CompletionItem {
            data: Some(json!({ "autoImport": { "name": "a" } })),
            ..item("fnauto")
        };
        let items = vec![
            snippet,
            filled_in,
            lines,
            with_an_import,
            auto_import,
            item("fnname"),
        ];
        assert_eq!(labels(items, "fn"), ["fnname"]);
    }

    #[test]
    fn the_arguments_stay_yours() {
        let called = CompletionItem {
            kind: Some(CompletionItemKind::METHOD),
            insert_text: Some("push(value)".to_string()),
            ..item("push")
        };
        let quoted = CompletionItem {
            insert_text: Some("push(group)".to_string()),
            ..item("push(group)")
        };
        let rows = shown(vec![called, quoted], "pu");
        let texts: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
        assert_eq!(texts, ["push", "push(group)"]);
    }

    #[test]
    fn a_row_replaces_the_word_or_the_part_the_server_names() {
        let range = Range::new(Position::new(0, 1), Position::new(0, 4));
        let edit = TextEdit::new(range, "?.size".to_string());
        let optional = CompletionItem {
            text_edit: Some(edit.into()),
            filter_text: Some(".size".to_string()),
            ..item("size?")
        };
        let rows = shown(vec![optional, item("simple")], "a.si");
        let columns = |row: &CompletionRow| (row.span.start.column, row.span.end.column);
        assert_eq!(
            (rows[0].text.as_str(), columns(&rows[0])),
            ("simple", (2, 4))
        );
        assert_eq!(
            (rows[1].text.as_str(), columns(&rows[1])),
            ("?.size", (1, 4))
        );
    }

    #[test]
    fn an_edit_away_from_your_word_is_left_out() {
        let edit = |start, end| CompletionItem {
            text_edit: Some(
                TextEdit::new(
                    Range::new(Position::new(0, start), Position::new(0, end)),
                    "size".to_string(),
                )
                .into(),
            ),
            ..item("size")
        };
        assert_eq!(labels(vec![edit(0, 1)], "a.si"), Vec::<String>::new());
        assert_eq!(labels(vec![edit(3, 4)], "a.si"), Vec::<String>::new());
        assert_eq!(labels(vec![edit(2, 4)], "a.si"), ["size"]);
    }

    #[test]
    fn a_detail_is_one_short_line() {
        let long = CompletionItem {
            detail: Some(format!("fn(\n  {})", "u64, ".repeat(100))),
            ..item("name")
        };
        let detail = shown(vec![long], "na")[0].detail.clone().unwrap();
        assert!(detail.starts_with("fn( u64, u64,"));
        assert_eq!(detail.chars().count(), LONGEST_DETAIL + 1);
    }
}
