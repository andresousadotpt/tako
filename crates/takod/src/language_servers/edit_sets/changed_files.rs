use std::path::{Path, PathBuf};

use lsp_types::TextEdit;

use super::cant_edit::{CantEdit, NotAllowed};
use super::operations::{Edited, Operation};

const MOST_FILES: usize = 1_000;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: PathBuf,
    pub is_new: bool,
    pub rename_from: Option<PathBuf>,
    pub version: Option<i32>,
    pub edits: Vec<TextEdit>,
}

impl ChangedFile {
    pub fn on_disk(&self) -> &Path {
        self.rename_from.as_ref().unwrap_or(&self.path)
    }
}

pub fn changed_files(
    operations: Vec<Operation>,
    real: impl Fn(&Path) -> Option<PathBuf>,
) -> Result<Vec<ChangedFile>, CantEdit> {
    let mut files: Vec<ChangedFile> = Vec::new();
    for operation in operations {
        let real = |path: &Path| real(path).ok_or_else(|| outside(path));
        match operation {
            Operation::Edit(edited) => edit(&mut files, real(&edited.path)?, edited)?,
            Operation::Create(path) => create(&mut files, &path, real(&path)?)?,
            Operation::Rename { from, to } => {
                rename(&mut files, (&from, real(&from)?), (&to, real(&to)?))?;
            }
            Operation::Delete(path) => return Err(not_allowed(NotAllowed::Deletes, &path)),
        }
        if files.len() > MOST_FILES {
            return Err(CantEdit::TooManyFiles);
        }
    }
    files.retain(|file| file.is_new || file.rename_from.is_some() || !file.edits.is_empty());
    Ok(files)
}

fn edit(files: &mut Vec<ChangedFile>, real: PathBuf, edited: Edited) -> Result<(), CantEdit> {
    if let Some(known) = files.iter_mut().find(|file| file.path == real) {
        if known.rename_from.is_some() && !known.edits.is_empty() {
            return Err(CantEdit::OutOfOrder);
        }
        let is_another_version = known
            .version
            .is_some_and(|version| edited.version.is_some_and(|edited| edited != version));
        if is_another_version {
            return Err(CantEdit::Changed(real));
        }
        known.version = known.version.or(edited.version);
        known.edits.extend(edited.edits);
        return Ok(());
    }
    if files
        .iter()
        .any(|file| file.rename_from.as_ref() == Some(&real))
    {
        return Err(CantEdit::OutOfOrder);
    }
    files.push(ChangedFile {
        path: real,
        version: edited.version,
        edits: edited.edits,
        ..ChangedFile::default()
    });
    Ok(())
}

fn create(files: &mut Vec<ChangedFile>, given: &Path, real: PathBuf) -> Result<(), CantEdit> {
    check_it_is_free(files, given, &real)?;
    files.push(ChangedFile {
        path: real,
        is_new: true,
        ..ChangedFile::default()
    });
    Ok(())
}

fn rename(
    files: &mut Vec<ChangedFile>,
    (given_from, from): (&Path, PathBuf),
    (given_to, to): (&Path, PathBuf),
) -> Result<(), CantEdit> {
    check_it_is_free(files, given_to, &to)?;
    if from.is_dir() {
        return Err(not_allowed(NotAllowed::RenamesAFolder, given_from));
    }
    match files.iter_mut().find(|file| file.path == from) {
        Some(known) if known.is_new || known.rename_from.is_some() => Err(CantEdit::OutOfOrder),
        Some(known) => {
            known.path = to;
            known.rename_from = Some(from);
            Ok(())
        }
        None => {
            files.push(ChangedFile {
                path: to,
                rename_from: Some(from),
                ..ChangedFile::default()
            });
            Ok(())
        }
    }
}

fn check_it_is_free(files: &[ChangedFile], given: &Path, real: &Path) -> Result<(), CantEdit> {
    let is_taken = real.symlink_metadata().is_ok() || files.iter().any(|file| file.path == real);
    if is_taken {
        Err(not_allowed(NotAllowed::Replaces, given))
    } else {
        Ok(())
    }
}

fn outside(path: &Path) -> CantEdit {
    not_allowed(NotAllowed::OutsideTheWorktree, path)
}

fn not_allowed(why: NotAllowed, path: &Path) -> CantEdit {
    CantEdit::NotAllowed {
        why,
        path: path.to_path_buf(),
        files: 1,
    }
}
