use std::fs;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};

use gpui_component::Rope;

use crate::editor::file_store::whole_files::{can_write, remove};
use crate::editor::file_store::{CantSave, DiskFile, save, save_again};
use crate::editor::folders::SessionFolders;

#[derive(Debug, Clone, PartialEq)]
pub struct OnDisk {
    pub file: DiskFile,
    pub text: Rope,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DiskStep {
    Write { old: Box<OnDisk>, new: Box<OnDisk> },
    Create(OnDisk),
    Remove(OnDisk),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stopped {
    pub path: PathBuf,
    pub error: CantSave,
    pub still_changed: Vec<PathBuf>,
}

impl DiskStep {
    pub fn path(&self) -> &Path {
        match self {
            DiskStep::Write { new, .. } => &new.file.path,
            DiskStep::Create(file) | DiskStep::Remove(file) => &file.file.path,
        }
    }

    pub fn back(self) -> DiskStep {
        match self {
            DiskStep::Write { mut old, mut new } => {
                mem::swap(&mut old, &mut new);
                DiskStep::Write { old, new }
            }
            DiskStep::Create(file) => DiskStep::Remove(file),
            DiskStep::Remove(file) => DiskStep::Create(file),
        }
    }

    fn check(&self, folders: &SessionFolders) -> Result<(), CantSave> {
        match self {
            DiskStep::Write { old, .. } => can_write(&old.file, folders),
            DiskStep::Remove(old) => can_write(&old.file, folders),
            DiskStep::Create(new) => match fs::symlink_metadata(&new.file.path) {
                Ok(_) => Err(CantSave::ChangedOnDisk),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error.into()),
            },
        }
    }

    fn run(&mut self, folders: &SessionFolders) -> Result<(), CantSave> {
        match self {
            DiskStep::Write { old, new } => {
                new.file = save(&old.file, &new.text.to_string(), folders)?;
            }
            DiskStep::Create(new) => {
                new.file = save_again(&new.file, &new.text.to_string(), folders)?;
            }
            DiskStep::Remove(old) => remove(&old.file, folders)?,
        }
        Ok(())
    }
}

pub fn run_all(
    mut steps: Vec<DiskStep>,
    folders: &SessionFolders,
) -> Result<Vec<DiskStep>, Stopped> {
    for step in &steps {
        step.check(folders).map_err(|error| Stopped {
            path: step.path().to_path_buf(),
            error,
            still_changed: Vec::new(),
        })?;
    }
    for next in 0..steps.len() {
        if let Err(error) = steps[next].run(folders) {
            let path = steps[next].path().to_path_buf();
            steps.truncate(next);
            return Err(Stopped {
                path,
                error,
                still_changed: put_back(steps, folders),
            });
        }
    }
    Ok(steps)
}

pub fn put_back(done: Vec<DiskStep>, folders: &SessionFolders) -> Vec<PathBuf> {
    let mut still_changed = Vec::new();
    for step in done.into_iter().rev() {
        let mut back = step.back();
        if let Err(error) = back.run(folders) {
            tracing::warn!(?error, "can't put a file back");
            still_changed.push(back.path().to_path_buf());
        }
    }
    still_changed
}

#[cfg(test)]
mod tests;
