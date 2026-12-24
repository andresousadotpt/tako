use std::borrow::Cow;
use std::path::{Path, PathBuf};

use lsp_types::{
    DocumentChangeOperation, DocumentChanges, OneOf, Position, TextDocumentEdit, TextEdit, Url,
    WorkspaceEdit,
};
use tako_protocol::RpcError;
use tako_protocol::language_server::{
    CantEditReason, EditBase, EditSet, FileEdits, MAX_TEXT_BYTES, SpanEdit, TextPlace, TextSpan,
};

use super::answers::file_path;
use super::documents::Lines;
use super::place::real_file;

const WINDOWS_LINE_END: &str = "\r\n";
const LINE_END: &str = "\n";

pub struct Base<'a> {
    pub file: &'a Path,
    pub shown: &'a Path,
    pub worktree: &'a Path,
    pub version: i32,
    pub text: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CantEdit {
    OutsideTheWorktree(PathBuf),
    AnotherFile(PathBuf),
    Overlap,
    Changed,
    NotInTheText,
    TooBig,
    NeedsACommand,
    Refused(String),
}

impl CantEdit {
    pub fn error(self, asked: &Path) -> RpcError {
        let (reason, message) = match &self {
            CantEdit::OutsideTheWorktree(_) => (
                CantEditReason::OutsideWorktree,
                "It changes a file outside this worktree.",
            ),
            CantEdit::AnotherFile(_) => (CantEditReason::Refused, "It also changes another file."),
            CantEdit::Overlap => (CantEditReason::Overlap, "Two of its changes overlap."),
            CantEdit::Changed => (CantEditReason::Changed, "The file changed in the meantime."),
            CantEdit::NotInTheText => (
                CantEditReason::Refused,
                "It changes a line that isn't in the file.",
            ),
            CantEdit::TooBig => (CantEditReason::Refused, "The file would get too big."),
            CantEdit::NeedsACommand => (
                CantEditReason::Refused,
                "It needs a command from the language server.",
            ),
            CantEdit::Refused(message) => (CantEditReason::Refused, message.as_str()),
        };
        let path = match &self {
            CantEdit::OutsideTheWorktree(path) | CantEdit::AnotherFile(path) => path,
            _ => asked,
        };
        RpcError::cant_make_edit(reason, path, message)
    }
}

pub fn edit_set(edit: WorkspaceEdit, base: &Base<'_>) -> Result<EditSet, CantEdit> {
    let mut edits = Vec::new();
    for file in edited_files(edit) {
        check_the_path(&file.path, base)?;
        if file.is_more_than_edits {
            return Err(CantEdit::AnotherFile(file.path));
        }
        if file.version.is_some_and(|version| version != base.version) {
            return Err(CantEdit::Changed);
        }
        edits.extend(file.edits);
    }
    one_file(edits, base)
}

pub fn one_file(edits: Vec<TextEdit>, base: &Base<'_>) -> Result<EditSet, CantEdit> {
    let edits = span_edits(edits, base.text)?;
    let file = FileEdits {
        path: base.shown.to_path_buf(),
        base: EditBase::Version(base.version),
        edits,
    };
    Ok(EditSet {
        files: (!file.edits.is_empty())
            .then_some(file)
            .into_iter()
            .collect(),
    })
}

pub fn changes_only(edit: &WorkspaceEdit, file: &Path) -> bool {
    let is_the_file = |path: &Path| path == file || real_file(path).as_deref() == Some(file);
    edited_files(edit.clone())
        .iter()
        .all(|edited| !edited.is_more_than_edits && is_the_file(&edited.path))
}

fn check_the_path(path: &Path, base: &Base<'_>) -> Result<(), CantEdit> {
    if path == base.file {
        return Ok(());
    }
    let real = real_file(path);
    if real.as_deref() == Some(base.file) {
        return Ok(());
    }
    let is_inside = real.as_deref().unwrap_or(path).starts_with(base.worktree);
    Err(if is_inside {
        CantEdit::AnotherFile(path.to_path_buf())
    } else {
        CantEdit::OutsideTheWorktree(path.to_path_buf())
    })
}

struct EditedFile {
    path: PathBuf,
    version: Option<i32>,
    edits: Vec<TextEdit>,
    is_more_than_edits: bool,
}

fn edited_files(edit: WorkspaceEdit) -> Vec<EditedFile> {
    match edit.document_changes {
        Some(DocumentChanges::Edits(files)) => files.into_iter().map(text_edits).collect(),
        Some(DocumentChanges::Operations(changes)) => changes.into_iter().map(change).collect(),
        None => {
            let files = edit.changes.unwrap_or_default().into_iter();
            let files = files.map(|(uri, edits)| EditedFile {
                path: path_of(&uri),
                version: None,
                edits,
                is_more_than_edits: false,
            });
            files.collect()
        }
    }
}

fn path_of(uri: &Url) -> PathBuf {
    file_path(uri).unwrap_or_else(|| PathBuf::from(uri.as_str()))
}

fn change(change: DocumentChangeOperation) -> EditedFile {
    use lsp_types::ResourceOp::{Create, Delete, Rename};
    let uri = match change {
        DocumentChangeOperation::Edit(edit) => return text_edits(edit),
        DocumentChangeOperation::Op(Create(create)) => create.uri,
        DocumentChangeOperation::Op(Rename(rename)) => rename.new_uri,
        DocumentChangeOperation::Op(Delete(delete)) => delete.uri,
    };
    EditedFile {
        path: path_of(&uri),
        version: None,
        edits: Vec::new(),
        is_more_than_edits: true,
    }
}

fn text_edits(file: TextDocumentEdit) -> EditedFile {
    let edits = file.edits.into_iter().map(|edit| match edit {
        OneOf::Left(edit) => edit,
        OneOf::Right(annotated) => annotated.text_edit,
    });
    EditedFile {
        path: path_of(&file.text_document.uri),
        version: file.text_document.version,
        edits: edits.collect(),
        is_more_than_edits: false,
    }
}

pub fn span_edits(edits: Vec<TextEdit>, text: &str) -> Result<Vec<SpanEdit>, CantEdit> {
    let lines = Lines::of(text);
    let has_windows_line_ends = text.contains(WINDOWS_LINE_END);
    let mut spans = Vec::with_capacity(edits.len());
    for edit in edits {
        let span = TextSpan {
            start: place(&lines, edit.range.start)?,
            end: place(&lines, edit.range.end)?,
        };
        if span.start > span.end {
            return Err(CantEdit::NotInTheText);
        }
        spans.push(SpanEdit {
            span,
            text: with_the_files_line_ends(&edit.new_text, has_windows_line_ends).into_owned(),
        });
    }
    spans.sort_by_key(|edit| (edit.span.start, edit.span.end));
    let overlaps = |pair: &[SpanEdit]| pair[1].span.start < pair[0].span.end;
    if spans.windows(2).any(overlaps) {
        return Err(CantEdit::Overlap);
    }
    let added: usize = spans.iter().map(|edit| edit.text.len()).sum();
    if text.len() + added > MAX_TEXT_BYTES && length_after(&spans, text) > MAX_TEXT_BYTES {
        return Err(CantEdit::TooBig);
    }
    Ok(spans)
}

fn place(lines: &Lines<'_>, position: Position) -> Result<TextPlace, CantEdit> {
    let end = lines.end();
    if position.line == end.line + 1 && position.character == 0 {
        return Ok(end);
    }
    lines.place(position).ok_or(CantEdit::NotInTheText)
}

fn with_the_files_line_ends(new: &str, has_windows_line_ends: bool) -> Cow<'_, str> {
    if !has_windows_line_ends && !new.contains(WINDOWS_LINE_END) {
        return Cow::Borrowed(new);
    }
    let plain = new.replace(WINDOWS_LINE_END, LINE_END);
    Cow::Owned(if has_windows_line_ends {
        plain.replace(LINE_END, WINDOWS_LINE_END)
    } else {
        plain
    })
}

fn length_after(edits: &[SpanEdit], text: &str) -> usize {
    let line_starts: Vec<usize> = text
        .split_inclusive('\n')
        .scan(0, |next, line| {
            let start = *next;
            *next += line.len();
            Some(start)
        })
        .collect();
    let offset = |place: TextPlace| {
        let line_start = line_starts.get(place.line as usize).copied();
        line_start.unwrap_or(text.len()) + place.column as usize
    };
    let removed: usize = edits
        .iter()
        .map(|edit| offset(edit.span.end) - offset(edit.span.start))
        .sum();
    let added: usize = edits.iter().map(|edit| edit.text.len()).sum();
    text.len() + added - removed
}

#[cfg(test)]
mod tests;
