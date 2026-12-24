use lsp_types::CompletionItem;
use tako_protocol::language_server::SpanEdit;

use super::kept::Word;
use crate::language_servers::edit_sets::span_edits;

const TYPESCRIPT_IMPORT: &str = "autoImport";
const RUST_IMPORTS: &str = "imports";

pub fn needs_an_import(item: &CompletionItem) -> bool {
    let has_edits = item
        .additional_text_edits
        .as_ref()
        .is_some_and(|edits| !edits.is_empty());
    let data = item.data.as_ref();
    let of_typescript = data.and_then(|data| data.get(TYPESCRIPT_IMPORT));
    let of_rust = data.and_then(|data| data.get(RUST_IMPORTS)?.as_array());
    has_edits
        || of_typescript.is_some_and(|import| !import.is_null())
        || of_rust.is_some_and(|imports| !imports.is_empty())
}

pub fn where_it_comes_from(item: &CompletionItem) -> Option<String> {
    let details = item.label_details.as_ref()?;
    let rust_use = details.detail.as_deref().and_then(|detail| {
        let detail = detail.trim().strip_prefix('(')?;
        detail.strip_suffix(')')
    });
    let source = rust_use.or(details.description.as_deref())?;
    Some(source.to_string())
}

pub fn import_edits(item: &CompletionItem, word: &Word) -> Vec<SpanEdit> {
    let edits = item.additional_text_edits.clone().unwrap_or_default();
    let edits = span_edits(edits, &word.text).unwrap_or_default();
    let is_away_from_the_word =
        |edit: &SpanEdit| edit.span.end.line < word.at.line || word.at.line < edit.span.start.line;
    if edits.iter().all(is_away_from_the_word) {
        edits
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use lsp_types::{CompletionItemLabelDetails, Position, Range, TextEdit};
    use serde_json::json;
    use tako_protocol::language_server::TextPlace;

    use super::*;

    fn from(detail: Option<&str>, description: Option<&str>) -> Option<String> {
        where_it_comes_from(&CompletionItem {
            label_details: Some(CompletionItemLabelDetails {
                detail: detail.map(str::to_string),
                description: description.map(str::to_string),
            }),
            ..CompletionItem::default()
        })
    }

    #[test]
    fn a_name_says_where_it_comes_from() {
        let rust = from(Some("(use std::time::Instant)"), Some("Instant"));
        assert_eq!(rust.as_deref(), Some("use std::time::Instant"));
        let typescript = from(None, Some("./time"));
        assert_eq!(typescript.as_deref(), Some("./time"));
        assert_eq!(where_it_comes_from(&CompletionItem::default()), None);
    }

    #[test]
    fn each_server_marks_an_import_in_its_own_way() {
        let with = |data| CompletionItem {
            data: Some(data),
            ..CompletionItem::default()
        };
        assert!(needs_an_import(&with(
            json!({ "autoImport": { "name": "a" } })
        )));
        assert!(needs_an_import(&with(json!({ "imports": [{}] }))));
        for data in [
            json!({ "autoImport": null }),
            json!({ "imports": [] }),
            json!(3),
        ] {
            assert!(!needs_an_import(&with(data)));
        }
    }

    #[test]
    fn an_import_never_touches_the_line_you_type_on() {
        let word = Word::new("a\n\nslee".into(), TextPlace { line: 2, column: 4 });
        let edits = |line| {
            let place = Position::new(line, 0);
            let edit = TextEdit::new(Range::new(place, place), "import b\n".to_string());
            let item = CompletionItem {
                additional_text_edits: Some(vec![edit]),
                ..CompletionItem::default()
            };
            import_edits(&item, &word).len()
        };
        assert_eq!((edits(0), edits(2), edits(9)), (1, 0, 0));
    }
}
