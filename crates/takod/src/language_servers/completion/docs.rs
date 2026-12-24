use lsp_types::{CompletionItem, Documentation};
use tako_protocol::language_server::{CompletionRowDocs, Language};
use tako_protocol::name_match::is_part_of_a_word;

use super::imports::import_edits;
use super::kept::Word;
use crate::language_servers::answers::shortened;

const LONGEST_CODE: usize = 300;
const LONGEST_DETAIL: usize = 200;
const LONGEST_DOCS: usize = 2_000;
const BLANK_LINE: &str = "\n\n";

pub fn row_docs(
    language: Language,
    item: &CompletionItem,
    needs_import: bool,
    word: &Word,
) -> CompletionRowDocs {
    let docs = item.documentation.as_ref().map(|docs| match docs {
        Documentation::String(text) => whole_parts(text),
        Documentation::MarkupContent(markup) => whole_parts(&markup.value),
    });
    let code = item
        .detail
        .as_deref()
        .filter(|detail| language == Language::Typescript && !detail.is_empty())
        .filter(|_| !needs_import);
    CompletionRowDocs {
        detail: code.and_then(|code| type_in(code, &item.label)),
        code: code.map(|code| shortened(code, LONGEST_CODE)),
        docs: docs.filter(|docs| !docs.is_empty()),
        import: import_edits(item, word),
    }
}

fn whole_parts(docs: &str) -> String {
    let docs = docs.trim();
    let Some((end, _)) = docs.char_indices().nth(LONGEST_DOCS) else {
        return docs.to_string();
    };
    match docs[..end].rfind(BLANK_LINE) {
        Some(blank_line) => format!("{}{BLANK_LINE}…", &docs[..blank_line]),
        None => shortened(docs, LONGEST_DOCS),
    }
}

fn type_in(code: &str, label: &str) -> Option<String> {
    let name = label.trim_end_matches('?');
    let after_the_name = code.match_indices(name).find_map(|(start, _)| {
        let before = code[..start].chars().next_back();
        let after = &code[start + name.len()..];
        let is_the_name = !before.is_some_and(is_part_of_a_word);
        (is_the_name && after.starts_with([':', '(', '<', '?'])).then_some(after)
    })?;
    let after_the_name = after_the_name.trim_start_matches(['?', ':']);
    let on_one_line: Vec<&str> = after_the_name.split_whitespace().collect();
    let found = shortened(&on_one_line.join(" "), LONGEST_DETAIL);
    (!found.is_empty()).then_some(found)
}

#[cfg(test)]
mod tests {
    use lsp_types::{Range, TextEdit};
    use tako_protocol::language_server::TextPlace;

    use super::*;

    fn word() -> Word {
        Word::new("\nsl".into(), TextPlace { line: 1, column: 2 })
    }

    fn docs_of(language: Language, item: &CompletionItem) -> CompletionRowDocs {
        row_docs(language, item, false, &word())
    }

    #[test]
    fn a_row_shows_the_type_behind_its_name() {
        for (code, label, expected) in [
            ("(property) width: number", "width", Some("number")),
            ("(property) width?: number", "width?", Some("number")),
            (
                "(method) Array<Batch>.splice(start: number): Batch[]",
                "splice",
                Some("(start: number): Batch[]"),
            ),
            (
                "function withRetry<T>(\n  fn: () => T,\n): T",
                "withRetry",
                Some("<T>( fn: () => T, ): T"),
            ),
            ("(property) a.value: value", "value", Some("value")),
            ("interface Window", "Window", None),
            ("const", "const", None),
        ] {
            assert_eq!(type_in(code, label).as_deref(), expected, "{code}");
        }
    }

    #[test]
    fn docs_keep_their_marks_and_end_after_a_whole_part() {
        let docs = "Makes a [`Duration`](https://example.com/a).\n\n```rust\nwait()\n```";
        assert_eq!(whole_parts(&format!("\n{docs}\n")), docs);
        let link = "[`Duration`](https://example.com/a)";
        let long = format!("{}\n\n{}", "a".repeat(LONGEST_DOCS - 10), link);
        let cut = whole_parts(&long);
        assert_eq!(cut, format!("{}\n\n…", "a".repeat(LONGEST_DOCS - 10)));
        let one_part = whole_parts(&"é".repeat(LONGEST_DOCS + 1));
        assert_eq!(one_part, format!("{}…", "é".repeat(LONGEST_DOCS)));
    }

    #[test]
    fn only_tsc_sends_code() {
        let item = CompletionItem {
            label: "sleep".to_string(),
            detail: Some("function sleep(ms: number): void".to_string()),
            documentation: Some(Documentation::String("Waits.\n\nMore.".to_string())),
            ..CompletionItem::default()
        };
        let docs = docs_of(Language::Typescript, &item);
        assert_eq!(docs.detail.as_deref(), Some("(ms: number): void"));
        assert_eq!(docs.code, item.detail);
        assert_eq!(docs.docs.as_deref(), Some("Waits.\n\nMore."));
        let docs = docs_of(Language::Rust, &item);
        assert_eq!((docs.detail, docs.code), (None, None));
        let empty = CompletionItem {
            documentation: Some(Documentation::String(" ".to_string())),
            ..CompletionItem::default()
        };
        let nothing = CompletionRowDocs::default();
        assert_eq!(docs_of(Language::Rust, &empty), nothing);
    }

    #[test]
    fn what_tsc_does_to_the_imports_isnt_code() {
        let edit = TextEdit::new(Range::default(), "import".to_string());
        let item = CompletionItem {
            detail: Some("Update import from \"./time\"".to_string()),
            additional_text_edits: Some(vec![edit]),
            ..CompletionItem::default()
        };
        let docs = row_docs(Language::Typescript, &item, true, &word());
        assert_eq!((docs.code, docs.import.len()), (None, 1));
    }
}
