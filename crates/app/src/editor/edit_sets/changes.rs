use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_component::Rope;
use tako_protocol::language_server::{EditBase, EditSet, FileEdits, SpanEdit};

use super::disk_steps::{DiskStep, OnDisk};
use super::{DoesntFit, OneEdit};
use crate::editor::file_store::{self, DiskFile};
use crate::editor::folders::SessionFolders;

#[derive(Debug, Clone)]
pub struct OpenText {
    pub now: Rope,
    pub saved: Rope,
    pub disk: DiskFile,
    pub version: Option<i32>,
    pub is_unsaved: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileChange {
    pub old_path: Option<PathBuf>,
    pub path: Option<PathBuf>,
    pub before: Rope,
    pub after: Rope,
    pub edit: Option<OneEdit>,
    pub steps: Vec<DiskStep>,
    pub stays_unsaved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CantRead {
    Changed(PathBuf),
    HasUnsavedText(PathBuf),
    DoesntFit,
}

impl From<DoesntFit> for CantRead {
    fn from(_: DoesntFit) -> CantRead {
        CantRead::DoesntFit
    }
}

struct Old {
    before: Rope,
    disk: OnDisk,
    is_unsaved: bool,
}

pub struct Sources<'a> {
    pub open: HashMap<PathBuf, OpenText>,
    pub folders: &'a SessionFolders,
}

pub fn places_in(set: &EditSet) -> usize {
    let places = |file: &FileEdits| file.edits.len() + usize::from(file.rename_from.is_some());
    set.files.iter().map(places).sum()
}

impl FileChange {
    pub fn some_path(&self) -> &Path {
        let path = self.path.as_ref().or(self.old_path.as_ref());
        path.expect("a change has a path")
    }

    pub fn back(self) -> FileChange {
        FileChange {
            old_path: self.path,
            path: self.old_path,
            edit: self.edit.map(|edit| edit.back(&self.before, &self.after)),
            before: self.after,
            after: self.before,
            steps: self.steps.into_iter().rev().map(DiskStep::back).collect(),
            stays_unsaved: self.stays_unsaved,
        }
    }
}

impl Sources<'_> {
    pub fn read(&self, set: EditSet) -> Result<Vec<FileChange>, CantRead> {
        let changes = set.files.into_iter().map(|file| self.change_of(file));
        let changes: Vec<Option<FileChange>> = changes.collect::<Result<_, _>>()?;
        Ok(changes.into_iter().flatten().collect())
    }

    fn change_of(&self, file: FileEdits) -> Result<Option<FileChange>, CantRead> {
        if file.base == EditBase::Create {
            return self.new_file(&file).map(Some);
        }
        let old_path = file.rename_from.as_ref().unwrap_or(&file.path);
        let old = self.old_text(old_path, &file.base)?;
        let edit = OneEdit::of(&with_the_line_ends_of_the_editor(&file.edits), &old.before)?;
        let is_moved = *old_path != file.path;
        if edit.is_none() && !is_moved {
            return Ok(None);
        }
        let after = match &edit {
            Some(edit) => edit.apply(&old.before),
            None => old.before.clone(),
        };
        let text_on_disk = if old.is_unsaved {
            old.disk.text.clone()
        } else {
            after.clone()
        };
        let steps = if is_moved {
            let new = OnDisk {
                file: old.disk.file.moved_to(&file.path, self.folders),
                text: text_on_disk,
            };
            self.must_be_in_the_session(&new.file)?;
            vec![DiskStep::Create(new), DiskStep::Remove(old.disk)]
        } else if old.is_unsaved {
            Vec::new()
        } else {
            let new = OnDisk {
                file: old.disk.file.clone(),
                text: text_on_disk,
            };
            vec![DiskStep::Write {
                old: Box::new(old.disk),
                new: Box::new(new),
            }]
        };
        Ok(Some(FileChange {
            old_path: Some(old_path.clone()),
            path: Some(file.path),
            before: old.before,
            after,
            edit,
            steps,
            stays_unsaved: old.is_unsaved,
        }))
    }

    fn new_file(&self, file: &FileEdits) -> Result<FileChange, CantRead> {
        if self.open.contains_key(&file.path) {
            return Err(CantRead::Changed(file.path.clone()));
        }
        let before = Rope::new();
        let edit = OneEdit::of(&with_the_line_ends_of_the_editor(&file.edits), &before)?;
        let after = edit
            .as_ref()
            .map_or_else(Rope::new, |edit| edit.apply(&before));
        let new = OnDisk {
            file: DiskFile::new_at(&file.path, self.folders),
            text: after.clone(),
        };
        self.must_be_in_the_session(&new.file)?;
        Ok(FileChange {
            old_path: None,
            path: Some(file.path.clone()),
            before,
            after,
            edit,
            steps: vec![DiskStep::Create(new)],
            stays_unsaved: false,
        })
    }

    fn old_text(&self, path: &Path, base: &EditBase) -> Result<Old, CantRead> {
        let changed = || CantRead::Changed(path.to_path_buf());
        match (self.open.get(path), base) {
            (Some(open), EditBase::Version(version)) if open.version == Some(*version) => {
                Ok(Old::open(open))
            }
            (Some(open), EditBase::Hash(_)) if open.is_unsaved => {
                Err(CantRead::HasUnsavedText(path.to_path_buf()))
            }
            (Some(open), EditBase::Hash(hash)) if open.disk.hash() == *hash => Ok(Old::open(open)),
            (None, EditBase::Hash(hash)) => {
                let read = file_store::open(path, self.folders).map_err(|_| changed())?;
                let (file, text) = read;
                self.must_be_in_the_session(&file)?;
                if file.path != path || file.hash() != *hash {
                    return Err(changed());
                }
                let text = Rope::from(text);
                Ok(Old {
                    before: text.clone(),
                    disk: OnDisk { file, text },
                    is_unsaved: false,
                })
            }
            _ => Err(changed()),
        }
    }

    fn must_be_in_the_session(&self, file: &DiskFile) -> Result<(), CantRead> {
        file.place.as_ref().map(drop).ok_or(CantRead::DoesntFit)
    }
}

impl Old {
    fn open(open: &OpenText) -> Old {
        Old {
            before: open.now.clone(),
            disk: OnDisk {
                file: open.disk.clone(),
                text: open.saved.clone(),
            },
            is_unsaved: open.is_unsaved,
        }
    }
}

fn with_the_line_ends_of_the_editor(edits: &[SpanEdit]) -> Vec<SpanEdit> {
    let edits = edits.iter().map(|edit| SpanEdit {
        span: edit.span,
        text: edit.text.replace("\r\n", "\n"),
    });
    edits.collect()
}

#[cfg(test)]
mod tests;
