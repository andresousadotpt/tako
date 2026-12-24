use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_lsp::ErrorCode;
use lsp_types::request::{CodeActionRequest, CodeActionResolveRequest, Formatting};
use lsp_types::{
    CodeAction, CodeActionKind, Diagnostic, DocumentFormattingParams, Position, Range,
    TextDocumentIdentifier, WorkspaceEdit,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{EditAction, EditSet, FixId, Indent, TextSpan};

use super::answers::shortened;
use super::check::top_folder;
use super::documents::{Lines, to_position};
use super::edit_sets::{
    AllowedPaths, Base, CantEdit, KnownTexts, OldName, changes_only, edit_set, new_name, one_file,
};
use super::fixes::FoundFixes;
use super::program_files::scan;
use super::running::{Answer, Ask, Gone, Request, blocking, or_nothing};
use super::{fixes, format, problem_requests, start_options};

const UNTIL_THE_SERVER_HEARS_OF_A_CHANGE: Duration = Duration::from_millis(300);
const LONGEST_REASON: usize = 200;

pub(super) type MadeEdits<T> = Result<Result<T, CantEdit>, Gone>;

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
        let kinds = start_options::kinds_in_the_menu(self.language);
        let params = fixes::params(text_document, range, kinds.clone(), problems);
        let texts = self.texts_now();
        let found = or_nothing(self.client.request::<CodeActionRequest>(params).await)?;
        let (file, opening, version) = (ask.file.clone(), ask.opening, ask.document.version);
        let found = blocking(move || {
            let found = FoundFixes {
                opening,
                version,
                texts,
                actions: fixes::that_only_edit(found.unwrap_or_default(), &kinds),
            };
            self.fixes.keep(&file, found)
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
        let mut made = self.edits_of(&action, ask, &text_document).await?;
        if matches!(made, Err(CantEdit::Changed(_))) && self.is_still_right(ask) {
            tokio::time::sleep(UNTIL_THE_SERVER_HEARS_OF_A_CHANGE).await;
            made = self.edits_of(&action, ask, &text_document).await?;
        }
        Ok(made
            .map(Answer::EditSet)
            .map_err(|cant| cant.error(&action, &ask.file, |path| self.shown_path(path))))
    }

    async fn edits_of(
        &self,
        action: &EditAction,
        ask: &Ask,
        text_document: &TextDocumentIdentifier,
    ) -> MadeEdits<EditSet> {
        let made = match action {
            EditAction::Rename { name, .. } => self.rename(name, ask, text_document).await?,
            EditAction::Fix { id } => self.fix(*id, ask).await?,
            EditAction::Format { indent } => self.format(*indent, ask, text_document).await?,
            EditAction::OrganizeImports => self.organize_imports(ask, text_document).await?,
        };
        let changed = CantEdit::Changed(ask.file.clone());
        Ok(made.and_then(|set| self.is_still_right(ask).then_some(set).ok_or(changed)))
    }

    fn is_still_right(&self, ask: &Ask) -> bool {
        let now = self.daemon.language_servers().text(&ask.file);
        now.is_some_and(|now| {
            now.opening == ask.opening && now.document.version == ask.document.version
        })
    }

    pub(super) fn texts_now(&self) -> KnownTexts {
        KnownTexts::now(self.daemon.language_servers().open_texts(&self.key))
    }

    pub(super) fn shown_path(&self, file: &Path) -> PathBuf {
        let open = self.daemon.language_servers().text(file);
        open.map_or_else(|| self.place.shown_path(file), |open| open.path)
    }

    async fn fix(&self, id: FixId, ask: &Ask) -> MadeEdits<EditSet> {
        let version = ask.document.version;
        let found = self.fixes.find(&ask.file, ask.opening, version, id);
        let Some((action, texts)) = found else {
            return Ok(Err(CantEdit::Changed(ask.file.clone())));
        };
        let (action, texts) = match action.edit {
            Some(_) => (action, texts),
            None => {
                let texts = self.texts_now();
                match self.edits_or_reason(self.resolve(action).await, ask)? {
                    Ok(action) => (action, texts),
                    Err(reason) => return Ok(Err(reason)),
                }
            }
        };
        if action.command.is_some() {
            return Ok(Err(CantEdit::NeedsACommand));
        }
        let makes_a_name = fixes::is_a(&action, &CodeActionKind::REFACTOR_EXTRACT);
        let set = self.checked(action.edit.unwrap_or_default(), ask, texts);
        let set = set.await?;
        Ok(set.map(|set| EditSet {
            new_name: makes_a_name
                .then(|| new_name(&set, &ask.document.text))
                .flatten(),
            ..set
        }))
    }

    async fn resolve(&self, action: CodeAction) -> async_lsp::Result<CodeAction> {
        self.client
            .request::<CodeActionResolveRequest>(action)
            .await
    }

    async fn organize_imports(
        &self,
        ask: &Ask,
        text_document: &TextDocumentIdentifier,
    ) -> MadeEdits<EditSet> {
        let end = to_position(&ask.document.text, Lines::of(&ask.document.text).end());
        let whole_file = Range::new(Position::default(), end);
        let kinds = vec![CodeActionKind::SOURCE_ORGANIZE_IMPORTS];
        let params = fixes::params(text_document.clone(), whole_file, kinds.clone(), Vec::new());
        let texts = self.texts_now();
        let found = self.client.request::<CodeActionRequest>(params).await;
        let found = match self.edits_or_reason(found, ask)? {
            Ok(found) => found.unwrap_or_default(),
            Err(reason) => return Ok(Err(reason)),
        };
        let file = ask.file.clone();
        let edit = blocking(move || {
            let found = fixes::that_only_edit(found, &kinds).into_iter();
            let mut edits = found.filter_map(|action| action.edit);
            edits.find(|edit| changes_only(edit, &file))
        });
        match edit.await {
            Ok(edit) => self.checked(edit.unwrap_or_default(), ask, texts).await,
            Err(error) => Ok(Err(CantEdit::Refused(error.message))),
        }
    }

    async fn format(
        &self,
        indent: Indent,
        ask: &Ask,
        text_document: &TextDocumentIdentifier,
    ) -> MadeEdits<EditSet> {
        let params = DocumentFormattingParams {
            text_document: text_document.clone(),
            options: format::options(indent),
            work_done_progress_params: Default::default(),
        };
        let texts = self.texts_now();
        let found = self.client.request::<Formatting>(params).await;
        match self.edits_or_reason(found, ask)? {
            Ok(Some(edits)) => {
                self.with_the_base(ask, texts, None, move |base| one_file(edits, base))
                    .await
            }
            Ok(None) => Ok(self.why_nothing_was_formatted(text_document).await),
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

    async fn checked(
        &self,
        edit: WorkspaceEdit,
        ask: &Ask,
        texts: KnownTexts,
    ) -> MadeEdits<EditSet> {
        self.with_the_base(ask, texts, None, move |base| edit_set(edit, base))
            .await
    }

    pub(super) async fn with_the_base(
        &self,
        ask: &Ask,
        texts: KnownTexts,
        old_name: Option<OldName>,
        make: impl FnOnce(&Base<'_>) -> Result<EditSet, CantEdit> + Send + 'static,
    ) -> MadeEdits<EditSet> {
        let (asked, place) = (ask.file.clone(), self.place.clone());
        let (daemon, key) = (Arc::clone(&self.daemon), self.key.clone());
        let git = self.daemon.git().await;
        let made = blocking(move || {
            let program_files = || scan(&top_folder(&git, &place)?, &place.real_folder);
            let made = make(&Base {
                texts: &texts,
                paths: AllowedPaths {
                    place: &place,
                    home: &daemon.config().home,
                    git: &git,
                    asked: &asked,
                    program_files: &program_files,
                },
                old_name: old_name.as_ref(),
            })?;
            let now = daemon.language_servers().open_texts(&key);
            let is_right = texts.are_still(&now);
            is_right.then_some(made).ok_or(CantEdit::Changed(asked))
        });
        Ok(made
            .await
            .unwrap_or_else(|error| Err(CantEdit::Refused(error.message))))
    }

    pub(super) fn edits_or_reason<T>(
        &self,
        answer: async_lsp::Result<T>,
        ask: &Ask,
    ) -> MadeEdits<T> {
        edits_or_reason(answer, &ask.file)
    }
}

fn edits_or_reason<T>(answer: async_lsp::Result<T>, asked: &Path) -> MadeEdits<T> {
    match answer {
        Ok(found) => Ok(Ok(found)),
        Err(async_lsp::Error::ServiceStopped) => Err(Gone),
        Err(async_lsp::Error::Response(error)) if is_about_an_old_text(error.code) => {
            Ok(Err(CantEdit::Changed(asked.to_path_buf())))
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

    const ASKED: &str = "/work/retry.rs";

    fn reason(code: ErrorCode, message: &str) -> CantEdit {
        let error = ResponseError::new(code, message);
        let answer: async_lsp::Result<()> = Err(async_lsp::Error::Response(error));
        match edits_or_reason(answer, Path::new(ASKED)) {
            Ok(Err(reason)) => reason,
            _ => panic!("no reason"),
        }
    }

    #[test]
    fn a_server_that_read_an_old_text_says_the_file_changed() {
        assert_eq!(
            reason(ErrorCode::CONTENT_MODIFIED, "old"),
            CantEdit::Changed(PathBuf::from(ASKED))
        );
        assert_eq!(
            reason(ErrorCode::INTERNAL_ERROR, "rustfmt isn't installed\nmore"),
            CantEdit::Refused("rustfmt isn't installed".to_string())
        );
        let gone: async_lsp::Result<()> = Err(async_lsp::Error::ServiceStopped);
        assert!(edits_or_reason(gone, Path::new(ASKED)).is_err());
    }
}
