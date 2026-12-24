use std::path::PathBuf;
use std::sync::Arc;

use async_lsp::ErrorCode;
use lsp_types::request::{CodeActionRequest, CodeActionResolveRequest, Formatting};
use lsp_types::{
    CodeAction, CodeActionKind, Diagnostic, DocumentFormattingParams, Position, Range,
    TextDocumentIdentifier, WorkspaceEdit,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{EditAction, EditSet, FixId, Indent, TextSpan};

use super::answers::shortened;
use super::documents::{Lines, to_position};
use super::edit_sets::{Base, CantEdit, edit_set, one_file};
use super::running::{Answer, Ask, Gone, Request, blocking, or_nothing};
use super::{fixes, format, problem_requests, start_options};

const LONGEST_REASON: usize = 200;

type MadeEdits<T> = Result<Result<T, CantEdit>, Gone>;

impl Request {
    pub(super) async fn fixes(
        self,
        span: TextSpan,
        ask: &Ask,
        text_document: TextDocumentIdentifier,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let text = &ask.document.text;
        let span = fixes::inside_the_word(text, span);
        let range = Range::new(to_position(text, span.start), to_position(text, span.end));
        let problems = self.problems_to_fix(range, &text_document).await;
        let kind = CodeActionKind::QUICKFIX;
        let params = fixes::params(text_document, range, kind.clone(), problems);
        let found = or_nothing(self.client.request::<CodeActionRequest>(params).await)?;
        let (file, opening, version) = (ask.file.clone(), ask.opening, ask.document.version);
        let found = blocking(move || {
            let found = fixes::that_only_edit(found.unwrap_or_default(), &kind, &file);
            self.fixes.keep(&file, opening, version, found)
        });
        Ok(found.await.map(Answer::Fixes))
    }

    async fn problems_to_fix(
        &self,
        range: Range,
        text_document: &TextDocumentIdentifier,
    ) -> Vec<Diagnostic> {
        if !start_options::fixes_only_problems_it_gets(self.language) {
            return Vec::new();
        }
        let problems = problem_requests::problems(&self.client, &text_document.uri).await;
        fixes::problems_at(problems.unwrap_or_default(), range)
    }

    pub(super) async fn make_edits(
        self,
        action: EditAction,
        ask: &Ask,
        text_document: TextDocumentIdentifier,
    ) -> Result<Result<Answer, RpcError>, Gone> {
        let made = match action {
            EditAction::Fix { id } => self.fix(id, ask).await?,
            EditAction::Format { indent } => self.format(indent, ask, text_document).await?,
            EditAction::OrganizeImports => self.organize_imports(ask, text_document).await?,
        };
        let set = made.and_then(|set| {
            self.is_still_right(ask)
                .then_some(set)
                .ok_or(CantEdit::Changed)
        });
        Ok(set
            .map(Answer::EditSet)
            .map_err(|cant| cant.error(&self.shown_path(ask))))
    }

    fn is_still_right(&self, ask: &Ask) -> bool {
        let now = self.daemon.language_servers().text(&ask.file);
        now.is_some_and(|now| {
            now.opening == ask.opening && now.document.version == ask.document.version
        })
    }

    fn shown_path(&self, ask: &Ask) -> PathBuf {
        let open = self.daemon.language_servers().text(&ask.file);
        open.map_or_else(|| self.place.shown_path(&ask.file), |open| open.path)
    }

    async fn fix(&self, id: FixId, ask: &Ask) -> MadeEdits<EditSet> {
        let version = ask.document.version;
        let Some(action) = self.fixes.find(&ask.file, ask.opening, version, id) else {
            return Ok(Err(CantEdit::Changed));
        };
        let action = match action.edit {
            Some(_) => action,
            None => match edits_or_reason(self.resolve(action).await)? {
                Ok(action) => action,
                Err(reason) => return Ok(Err(reason)),
            },
        };
        if action.command.is_some() {
            return Ok(Err(CantEdit::NeedsACommand));
        }
        self.checked(action.edit.unwrap_or_default(), ask).await
    }

    async fn resolve(&self, action: CodeAction) -> async_lsp::Result<CodeAction> {
        self.client
            .request::<CodeActionResolveRequest>(action)
            .await
    }

    async fn organize_imports(
        &self,
        ask: &Ask,
        text_document: TextDocumentIdentifier,
    ) -> MadeEdits<EditSet> {
        let end = to_position(&ask.document.text, Lines::of(&ask.document.text).end());
        let whole_file = Range::new(Position::default(), end);
        let kind = CodeActionKind::SOURCE_ORGANIZE_IMPORTS;
        let params = fixes::params(text_document, whole_file, kind.clone(), Vec::new());
        let found = edits_or_reason(self.client.request::<CodeActionRequest>(params).await)?;
        let found = match found {
            Ok(found) => found.unwrap_or_default(),
            Err(reason) => return Ok(Err(reason)),
        };
        let file = ask.file.clone();
        let edit = blocking(move || {
            let found = fixes::that_only_edit(found, &kind, &file).into_iter();
            found.filter_map(|action| action.edit).next()
        });
        match edit.await {
            Ok(edit) => self.checked(edit.unwrap_or_default(), ask).await,
            Err(error) => Ok(Err(CantEdit::Refused(error.message))),
        }
    }

    async fn format(
        &self,
        indent: Indent,
        ask: &Ask,
        text_document: TextDocumentIdentifier,
    ) -> MadeEdits<EditSet> {
        let params = DocumentFormattingParams {
            text_document: text_document.clone(),
            options: format::options(indent),
            work_done_progress_params: Default::default(),
        };
        let found = edits_or_reason(self.client.request::<Formatting>(params).await)?;
        match found {
            Ok(Some(edits)) => {
                self.with_the_base(ask, move |base| one_file(edits, base))
                    .await
            }
            Ok(None) => Ok(self.why_nothing_was_formatted(&text_document).await),
            Err(reason) => Ok(Err(reason)),
        }
    }

    async fn why_nothing_was_formatted(
        &self,
        text_document: &TextDocumentIdentifier,
    ) -> Result<EditSet, CantEdit> {
        if !format::hides_syntax_errors(self.language) {
            return Ok(EditSet::default());
        }
        let problems = problem_requests::problems(&self.client, &text_document.uri).await;
        match format::first_syntax_error(&problems.unwrap_or_default()) {
            Some(error) => Err(CantEdit::Refused(error)),
            None => Ok(EditSet::default()),
        }
    }

    async fn checked(&self, edit: WorkspaceEdit, ask: &Ask) -> MadeEdits<EditSet> {
        self.with_the_base(ask, move |base| edit_set(edit, base))
            .await
    }

    async fn with_the_base(
        &self,
        ask: &Ask,
        make: impl FnOnce(&Base<'_>) -> Result<EditSet, CantEdit> + Send + 'static,
    ) -> MadeEdits<EditSet> {
        let (file, shown) = (ask.file.clone(), self.shown_path(ask));
        let worktree = self.place.real_folder.clone();
        let (version, text) = (ask.document.version, Arc::clone(&ask.document.text));
        let made = blocking(move || {
            make(&Base {
                file: &file,
                shown: &shown,
                worktree: &worktree,
                version,
                text: &text,
            })
        });
        Ok(made
            .await
            .unwrap_or_else(|error| Err(CantEdit::Refused(error.message))))
    }
}

fn edits_or_reason<T>(answer: async_lsp::Result<T>) -> MadeEdits<T> {
    match answer {
        Ok(found) => Ok(Ok(found)),
        Err(async_lsp::Error::ServiceStopped) => Err(Gone),
        Err(async_lsp::Error::Response(error)) if is_about_an_old_text(error.code) => {
            Ok(Err(CantEdit::Changed))
        }
        Err(async_lsp::Error::Response(error)) => {
            let first_line = error.message.lines().next().unwrap_or_default();
            Ok(Err(CantEdit::Refused(shortened(
                first_line,
                LONGEST_REASON,
            ))))
        }
        Err(error) => Ok(Err(CantEdit::Refused(error.to_string()))),
    }
}

fn is_about_an_old_text(code: ErrorCode) -> bool {
    code == ErrorCode::CONTENT_MODIFIED
        || code == ErrorCode::SERVER_CANCELLED
        || code == ErrorCode::REQUEST_CANCELLED
}

#[cfg(test)]
mod tests {
    use async_lsp::ResponseError;

    use super::*;

    fn reason(code: ErrorCode, message: &str) -> CantEdit {
        let error = ResponseError::new(code, message);
        let answer: async_lsp::Result<()> = Err(async_lsp::Error::Response(error));
        match edits_or_reason(answer) {
            Ok(Err(reason)) => reason,
            _ => panic!("no reason"),
        }
    }

    #[test]
    fn a_server_that_read_an_old_text_says_the_file_changed() {
        assert_eq!(
            reason(ErrorCode::CONTENT_MODIFIED, "old"),
            CantEdit::Changed
        );
        assert_eq!(
            reason(ErrorCode::INTERNAL_ERROR, "rustfmt isn't installed\nmore"),
            CantEdit::Refused("rustfmt isn't installed".to_string())
        );
        let gone: async_lsp::Result<()> = Err(async_lsp::Error::ServiceStopped);
        assert!(edits_or_reason(gone).is_err());
    }
}
