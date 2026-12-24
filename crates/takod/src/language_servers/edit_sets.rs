mod allowed_paths;
mod cant_edit;
mod changed_files;
mod known_texts;
mod new_name;
mod old_name;
mod operations;
mod spans;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use lsp_types::{Position, TextEdit, WorkspaceEdit};
use tako_protocol::language_server::{EditBase, EditSet, FileEdits, SpanEdit};

pub use self::allowed_paths::AllowedPaths;
pub use self::cant_edit::CantEdit;
use self::changed_files::{ChangedFile, changed_files};
pub use self::known_texts::{KnownText, KnownTexts};
pub use self::new_name::new_name;
pub use self::old_name::OldName;
use self::operations::{Operation, operations};
use self::spans::BadSpans;
pub use self::spans::span_edits;
use super::place::real_file;

pub struct Base<'a> {
    pub texts: &'a KnownTexts,
    pub paths: AllowedPaths<'a>,
    pub old_name: Option<&'a OldName>,
}

impl Base<'_> {
    fn shown(&self, real: &Path) -> PathBuf {
        match self.texts.open(real) {
            Some(open) => open.path.clone(),
            None => self.paths.place.shown_path(real),
        }
    }
}

pub fn edit_set(edit: WorkspaceEdit, base: &Base<'_>) -> Result<EditSet, CantEdit> {
    let operations = operations(edit);
    let paths: Vec<PathBuf> = operations
        .iter()
        .flat_map(Operation::paths)
        .cloned()
        .collect();
    base.paths.check(&paths)?;
    let files = changed_files(operations, |path| base.paths.real(path))?;
    let files = files.into_iter().map(|file| file_edits(file, base));
    Ok(EditSet {
        files: files.collect::<Result<_, _>>()?,
        new_name: None,
    })
}

pub fn one_file(edits: Vec<TextEdit>, base: &Base<'_>) -> Result<EditSet, CantEdit> {
    let file = ChangedFile {
        path: base.paths.asked.to_path_buf(),
        edits,
        ..ChangedFile::default()
    };
    let changed = !file.edits.is_empty();
    let files = changed.then(|| file_edits(file, base)).into_iter();
    Ok(EditSet {
        files: files.collect::<Result<_, _>>()?,
        new_name: None,
    })
}

pub fn changes_only(edit: &WorkspaceEdit, file: &Path) -> bool {
    let is_the_file = |path: &Path| path == file || real_file(path).as_deref() == Some(file);
    operations(edit.clone())
        .iter()
        .all(|operation| matches!(operation, Operation::Edit(edited) if is_the_file(&edited.path)))
}

pub fn changes_at(edit: &WorkspaceEdit, file: &Path, position: Position) -> bool {
    operations(edit.clone()).iter().any(|operation| {
        let Operation::Edit(edited) = operation else {
            return false;
        };
        let is_the_file = edited.path == file || real_file(&edited.path).as_deref() == Some(file);
        let covers = |edit: &TextEdit| (edit.range.start..=edit.range.end).contains(&position);
        is_the_file && edited.edits.iter().any(covers)
    })
}

fn file_edits(file: ChangedFile, base: &Base<'_>) -> Result<FileEdits, CantEdit> {
    let known = if file.is_new {
        KnownText {
            base: EditBase::Create,
            text: Arc::from(""),
        }
    } else {
        base.texts.of(file.on_disk())?
    };
    let is_another_version = file
        .version
        .is_some_and(|version| known.base != EditBase::Version(version));
    if is_another_version {
        return Err(CantEdit::Changed(file.on_disk().to_path_buf()));
    }
    let on_disk = file.on_disk().to_path_buf();
    let edits = spans(file.edits, &known.text, &on_disk)?;
    if let Some(name) = base.old_name
        && !name.is_replaced_by(&edits, &known.text)
    {
        return Err(CantEdit::Changed(on_disk));
    }
    Ok(FileEdits {
        path: base.shown(&file.path),
        base: known.base,
        rename_from: file.rename_from.map(|from| base.shown(&from)),
        edits,
    })
}

fn spans(edits: Vec<TextEdit>, text: &str, file: &Path) -> Result<Vec<SpanEdit>, CantEdit> {
    span_edits(edits, text).map_err(|bad| match bad {
        BadSpans::Overlap => CantEdit::Overlap(file.to_path_buf()),
        BadSpans::NotInTheText => CantEdit::NotInTheText,
        BadSpans::TooBig => CantEdit::TooBig,
    })
}

#[cfg(test)]
mod tests;
