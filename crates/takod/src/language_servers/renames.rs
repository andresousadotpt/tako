mod new_names;

use std::ops::Range as Columns;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsp_types::request::{GotoDefinition, PrepareRenameRequest, Rename};
use lsp_types::{
    Location, Position, PrepareRenameResponse, Range, RenameParams, TextDocumentIdentifier,
    TextDocumentPositionParams, WorkspaceEdit,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{EditAction, EditSet, TextPlace, TextSpan};
use tako_protocol::name_match::is_part_of_a_word;

use self::new_names::why_it_isnt_a_name;
use super::answers::file_path;
use super::documents::{Lines, floor_char_boundary, line_of, small, to_position};
use super::edit_sets::{CantEdit, KnownTexts, OldName, changes_at, edit_set};
use super::making_edits::MadeEdits;
use super::place::real_file;
use super::running::{Answer, Ask, Gone, Request, blocking};
use super::start_options;

const FROM_THE_LIBRARY: &str = "standard TypeScript library";
const NOTHING_TO_RENAME: &str = "There's no name here.";

struct NameAt {
    text: String,
    span: TextSpan,
}

struct From {
    at: TextDocumentPositionParams,
    is_the_definition: bool,
}

impl Request {
    pub(super) async fn can_rename(
        self,
        ask: &Ask,
        at: TextDocumentPositionParams,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let name = self.name_at(ask, at).await?;
        let action = EditAction::Rename {
            at: ask.at,
            name: String::new(),
        };
        Ok(name
            .map(|name| Answer::CanRename(name.span))
            .map_err(|cant| cant.error(&action, &ask.file, |path| self.shown_path(path))))
    }

    async fn name_at(&self, ask: &Ask, at: TextDocumentPositionParams) -> MadeEdits<NameAt> {
        let text = &ask.document.text;
        let word = word_at(text, ask.at);
        let found = self.client.request::<PrepareRenameRequest>(at).await;
        let found = match self.edits_or_reason(found, ask)? {
            Ok(found) => found,
            Err(CantEdit::Refused(reason)) => {
                let word = word.and_then(|span| Lines::of(text).on_one_line(span));
                return Ok(Err(CantEdit::Refused(shown_reason(word, reason))));
            }
            Err(reason) => return Ok(Err(reason)),
        };
        let lines = Lines::of(text);
        let place = |position| lines.place(position).unwrap_or_default();
        let span = match found {
            Some(
                PrepareRenameResponse::Range(range)
                | PrepareRenameResponse::RangeWithPlaceholder { range, .. },
            ) => Some(TextSpan {
                start: place(range.start),
                end: place(range.end),
            }),
            Some(PrepareRenameResponse::DefaultBehavior { .. }) => word,
            None => None,
        };
        let name = span.and_then(|span| {
            let text = lines.on_one_line(span)?.to_string();
            (!text.is_empty()).then_some(NameAt { text, span })
        });
        Ok(name.ok_or_else(|| CantEdit::Refused(NOTHING_TO_RENAME.to_string())))
    }

    pub(super) async fn rename(
        &self,
        new: &str,
        ask: &Ask,
        text_document: &TextDocumentIdentifier,
    ) -> MadeEdits<EditSet> {
        let at = TextDocumentPositionParams {
            text_document: text_document.clone(),
            position: to_position(&ask.document.text, ask.at),
        };
        let old = match self.name_at(ask, at.clone()).await? {
            Ok(old) => old.text,
            Err(reason) => return Ok(Err(reason)),
        };
        if old == new {
            return Ok(Ok(EditSet::default()));
        }
        if let Some(why) = why_it_isnt_a_name(self.language, &old, new) {
            return Ok(Err(CantEdit::Refused(why)));
        }
        let texts = self.texts_now();
        let mut starts = vec![From {
            at: at.clone(),
            is_the_definition: false,
        }];
        if start_options::renames_every_use_only_from_the_definition(self.language) {
            starts.splice(0..0, self.definition(&at, &old, &texts).await?);
        }
        for start in starts {
            let edit = match self.ask_to_rename(new, start.at, ask).await? {
                Ok(Some(edit)) => edit,
                Err(reason) if !start.is_the_definition => return Ok(Err(reason)),
                Ok(None) | Err(_) => continue,
            };
            if start.is_the_definition && !changes_at(&edit, &ask.file, at.position) {
                continue;
            }
            let old = Some(OldName(old));
            return self
                .with_the_base(ask, texts, old, move |base| edit_set(edit, base))
                .await;
        }
        Ok(Err(CantEdit::Refused(NOTHING_TO_RENAME.to_string())))
    }

    async fn ask_to_rename(
        &self,
        new: &str,
        at: TextDocumentPositionParams,
        ask: &Ask,
    ) -> MadeEdits<Option<WorkspaceEdit>> {
        let params = RenameParams {
            text_document_position: at,
            new_name: new.to_string(),
            work_done_progress_params: Default::default(),
        };
        let answer = self.client.request::<Rename>(params).await;
        self.edits_or_reason(answer, ask)
    }

    async fn definition(
        &self,
        at: &TextDocumentPositionParams,
        old: &str,
        texts: &KnownTexts,
    ) -> Result<Option<From>, Gone> {
        let definitions = self.go_to::<GotoDefinition>(at.clone()).await?;
        let (old, texts) = (old.to_string(), texts.clone());
        let folder = self.place.real_folder.clone();
        let found = blocking(move || {
            definitions
                .into_iter()
                .find(|definition| is_named(definition, &old, &texts, &folder))
        });
        let found = found.await.unwrap_or_default();
        Ok(found
            .map(|definition| TextDocumentPositionParams {
                text_document: TextDocumentIdentifier {
                    uri: definition.uri,
                },
                position: definition.range.start,
            })
            .filter(|definition| definition != at)
            .map(|at| From {
                at,
                is_the_definition: true,
            }))
    }
}

fn is_named(definition: &Location, name: &str, texts: &KnownTexts, folder: &Path) -> bool {
    let text = file_path(&definition.uri)
        .and_then(|path| real_file(&path))
        .filter(|path| path.starts_with(folder))
        .and_then(|path: PathBuf| texts.of(&path).ok());
    let is_the_name = |text: &Arc<str>| {
        let lines = Lines::of(text);
        let span = span_of(&lines, definition.range);
        span.and_then(|span| lines.on_one_line(span)) == Some(name)
    };
    text.is_some_and(|known| is_the_name(&known.text))
}

fn span_of(lines: &Lines<'_>, range: Range) -> Option<TextSpan> {
    let place = |position: Position| lines.place(position);
    Some(TextSpan {
        start: place(range.start)?,
        end: place(range.end)?,
    })
}

fn word_at(text: &str, at: TextPlace) -> Option<TextSpan> {
    let line = line_of(text, at.line);
    let column = floor_char_boundary(line, at.column as usize);
    let word: Columns<usize> = {
        let before = line[..column].trim_end_matches(is_part_of_a_word);
        let after = line[column..].trim_start_matches(is_part_of_a_word);
        before.len()..line.len() - after.len()
    };
    let place = |column| TextPlace {
        line: at.line,
        column: small(column),
    };
    (!word.is_empty()).then(|| TextSpan {
        start: place(word.start),
        end: place(word.end),
    })
}

fn shown_reason(word: Option<&str>, reason: String) -> String {
    match word {
        Some(word) if reason.contains(FROM_THE_LIBRARY) => {
            format!("{word} is part of TypeScript.")
        }
        _ => reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_is_around_the_caret() {
        let at = |column| {
            let place = TextPlace { line: 1, column };
            word_at("\na(élan_1)", place).map(|span| (span.start.column, span.end.column))
        };
        assert_eq!(at(0), Some((0, 1)));
        assert_eq!(at(4), Some((2, 9)));
        assert_eq!(at(9), Some((2, 9)));
        assert_eq!(at(10), None);
    }

    #[test]
    fn a_name_from_the_library_says_so() {
        let reason =
            "You cannot rename elements that are defined in the standard TypeScript library.";
        let shown = |word| shown_reason(word, reason.to_string());
        assert_eq!(shown(Some("Error")), "Error is part of TypeScript.");
        assert_eq!(shown(None), reason);
        let other = shown_reason(Some("a"), "No references found at position".to_string());
        assert_eq!(other, "No references found at position");
    }
}
