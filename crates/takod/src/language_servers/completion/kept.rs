use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lsp_types::{CompletionItem, CompletionResponse};
use tako_protocol::language_server::{
    CompletionRow, CompletionRowDocs, MAX_COMPLETION_ROWS, TextPlace, TextSpan,
};
use tako_protocol::name_match::word_before;

use super::names::{Name, best, names};
use crate::language_servers::documents::{floor_char_boundary, line_of, line_start, small};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: Arc<str>,
    pub at: TextPlace,
    start: usize,
    caret: usize,
}

impl Word {
    pub fn new(text: Arc<str>, at: TextPlace) -> Word {
        let line = line_of(&text, at.line);
        let column = floor_char_boundary(line, at.column as usize);
        let caret = line_start(&text, at.line) + column;
        let start = caret - word_before(&line[..column]).len();
        let at = TextPlace {
            line: at.line,
            column: small(column),
        };
        Word {
            text,
            at,
            start,
            caret,
        }
    }

    pub fn before_the_caret(&self) -> &str {
        &self.text[..self.caret]
    }

    pub fn typed(&self) -> &str {
        &self.text[self.start..self.caret]
    }

    pub fn span(&self) -> TextSpan {
        let start = TextPlace {
            line: self.at.line,
            column: self.at.column - small(self.typed().len()),
        };
        TextSpan {
            start,
            end: self.at,
        }
    }

    fn goes_on_from(&self, asked: &Word) -> bool {
        self.typed().starts_with(asked.typed())
            && self.text[..self.start] == asked.text[..asked.start]
            && self.text[self.caret..] == asked.text[asked.caret..]
    }
}

#[derive(Debug)]
pub struct Kept {
    file: PathBuf,
    opening: u64,
    version: i32,
    asked: Word,
    now: Word,
    is_complete: bool,
    names: Vec<Name>,
    shown: Vec<usize>,
    docs: HashMap<usize, CompletionRowDocs>,
}

impl Kept {
    pub fn new(
        file: PathBuf,
        opening: u64,
        asked: Word,
        answer: Option<CompletionResponse>,
    ) -> Kept {
        let is_complete = match &answer {
            Some(CompletionResponse::List(list)) => !list.is_incomplete,
            Some(CompletionResponse::Array(_)) => true,
            None => false,
        };
        let names = answer.map_or_else(Vec::new, |answer| names(answer, &asked));
        Kept {
            file,
            opening,
            version: 0,
            now: asked.clone(),
            asked,
            is_complete,
            names,
            shown: Vec::new(),
            docs: HashMap::new(),
        }
    }

    pub fn answers(&self, file: &Path, opening: u64, word: &Word) -> bool {
        self.is_complete
            && self.file == file
            && self.opening == opening
            && word.goes_on_from(&self.asked)
    }

    pub fn rows(&mut self, version: i32, word: &Word) -> Vec<CompletionRow> {
        self.version = version;
        self.now = word.clone();
        self.shown = best(&self.names, word.typed(), MAX_COMPLETION_ROWS);
        self.shown
            .iter()
            .map(|index| self.names[*index].row(&self.asked, word))
            .collect()
    }
}

#[derive(Debug, Clone, Default)]
pub struct KeptCompletion(Arc<Mutex<Option<Kept>>>);

pub struct ShownRow {
    pub index: usize,
    pub item: CompletionItem,
    pub needs_import: bool,
    pub word: Word,
    pub docs: Option<CompletionRowDocs>,
}

impl KeptCompletion {
    pub fn take(&self) -> Option<Kept> {
        self.kept().take()
    }

    pub fn keep(&self, kept: Kept) {
        *self.kept() = Some(kept);
    }

    pub fn shown(&self, file: &Path, version: i32) -> Vec<ShownRow> {
        let kept = self.kept();
        let Some(kept) = kept.as_ref().filter(|kept| kept.is_for(file, version)) else {
            return Vec::new();
        };
        let rows = kept.shown.iter().map(|index| ShownRow {
            index: *index,
            item: kept.names[*index].item.clone(),
            needs_import: kept.names[*index].needs_import,
            word: kept.now.clone(),
            docs: kept.docs.get(index).cloned(),
        });
        rows.collect()
    }

    pub fn keep_docs(
        &self,
        file: &Path,
        version: i32,
        docs: impl IntoIterator<Item = (usize, CompletionRowDocs)>,
    ) {
        let mut kept = self.kept();
        if let Some(kept) = kept.as_mut().filter(|kept| kept.is_for(file, version)) {
            kept.docs.extend(docs);
        }
    }

    fn kept(&self) -> MutexGuard<'_, Option<Kept>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Kept {
    fn is_for(&self, file: &Path, version: i32) -> bool {
        self.file == file && self.version == version
    }
}

#[cfg(test)]
mod tests {
    use lsp_types::CompletionList;

    use super::*;

    const FILE: &str = "/work/a.ts";

    fn word(before: &str, after: &str) -> Word {
        let line = before.rfind('\n').map_or(0, |newline| newline + 1);
        let at = TextPlace {
            line: small(before.matches('\n').count()),
            column: small(before.len() - line),
        };
        Word::new(format!("{before}{after}").into(), at)
    }

    fn answer(labels: &[&str], is_incomplete: bool) -> Option<CompletionResponse> {
        let items = labels.iter().map(|label| CompletionItem {
            label: label.to_string(),
            ..CompletionItem::default()
        });
        Some(CompletionResponse::List(CompletionList {
            is_incomplete,
            items: items.collect(),
        }))
    }

    fn kept(asked: Word, is_incomplete: bool) -> Kept {
        let names = ["width", "window", "wait"];
        Kept::new(FILE.into(), 1, asked, answer(&names, is_incomplete))
    }

    #[test]
    fn one_answer_is_for_the_whole_word() {
        let mut kept = kept(word("// é\nawait w", ";\n"), false);
        let longer = word("// é\nawait wid", ";\n");
        assert!(kept.answers(Path::new(FILE), 1, &longer));
        let rows = kept.rows(4, &longer);
        let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["width", "window"]);
        let place = |column| TextPlace { line: 1, column };
        let span = TextSpan {
            start: place(6),
            end: place(9),
        };
        assert_eq!(rows[0].span, span);
    }

    #[test]
    fn another_word_file_or_text_needs_a_new_answer() {
        let kept = kept(word("await w", ";\n"), false);
        let asks_again = |file: &str, opening, word| !kept.answers(Path::new(file), opening, &word);
        assert!(!asks_again(FILE, 1, word("await wi", ";\n")));
        assert!(asks_again("/work/b.ts", 1, word("await wi", ";\n")));
        assert!(asks_again(FILE, 2, word("await wi", ";\n")));
        assert!(asks_again(FILE, 1, word("await x", ";\n")));
        assert!(asks_again(FILE, 1, word("await ", ";\n")));
        assert!(asks_again(FILE, 1, word("await wi.w", ";\n")));
        assert!(asks_again(FILE, 1, word("avoid wi", ";\n")));
        assert!(asks_again(FILE, 1, word("await wi", ",\n")));
    }

    #[test]
    fn an_answer_that_isnt_complete_is_for_one_key() {
        let longer = word("await wi", "");
        let incomplete = kept(word("await w", ""), true);
        assert!(!incomplete.answers(Path::new(FILE), 1, &longer));
        let failed = Kept::new(FILE.into(), 1, word("await w", ""), None);
        assert!(!failed.answers(Path::new(FILE), 1, &longer));
    }

    #[test]
    fn a_place_outside_the_text_has_no_word() {
        for (line, column) in [(0, 99), (9, 0), (9, 99)] {
            let word = Word::new("wide".into(), TextPlace { line, column });
            assert!(word.span().start <= word.at);
        }
        let past_the_end = Word::new("wide".into(), TextPlace { line: 9, column: 4 });
        assert_eq!(past_the_end.typed(), "");
    }

    #[test]
    fn docs_are_only_for_the_list_you_see() {
        let asked = word("await wi", "");
        let mut list = kept(asked.clone(), false);
        assert_eq!(list.rows(7, &asked).len(), 3);
        let keeper = KeptCompletion::default();
        keeper.keep(list);
        let file = Path::new(FILE);
        assert!(keeper.shown(file, 6).is_empty());
        let docs = CompletionRowDocs {
            docs: Some("Docs".to_string()),
            ..CompletionRowDocs::default()
        };
        let index = keeper.shown(file, 7)[1].index;
        keeper.keep_docs(file, 6, [(index, CompletionRowDocs::default())]);
        keeper.keep_docs(file, 7, [(index, docs.clone())]);
        let shown = keeper.shown(file, 7);
        assert_eq!(shown[0].docs, None);
        assert_eq!(shown[1].docs, Some(docs));
    }
}
