use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use tako_platform::files::{Folder, Mode};

use super::CantMake;
use super::gitignore::Gitignore;
use super::replaced::Aside;
use crate::git::GitError;
use crate::git::first_commit::{NewRepo, You};

const GIT_FOLDER: &str = ".git";
const INDEX: &str = "index";
const INDEX_LOCK: &str = "index.lock";
const OBJECTS: &str = "objects";
const NEW_FILE: Mode = 0o666;

pub struct Ready<'a> {
    pub root: &'a Folder,
    pub place: &'a Folder,
    pub repo: &'a NewRepo,
    pub gitignore: Option<&'a Gitignore>,
}

impl Ready<'_> {
    pub fn as_a_new_repo(&self) -> Result<(), CantMake> {
        let gitignore = self.gitignore.map(|one| one.write(self.root)).transpose()?;
        let name = OsStr::new(GIT_FOLDER);
        match self.place.move_to_a_free_name(name, self.root, name) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(CantMake::Changed);
            }
            moved => moved?,
        }
        if let Some(gitignore) = gitignore {
            gitignore.keep();
        }
        Ok(())
    }

    pub fn in_your_repo(&self, existing: &Path, commit: &str, you: &You) -> Result<(), CantMake> {
        let git_folder = self.root.open_folder(OsStr::new(GIT_FOLDER))?;
        let index = match Aside::make(&git_folder, INDEX_LOCK, NEW_FILE) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(CantMake::GitIsBusy);
            }
            made => made?,
        };
        let new_index = fs::read(self.repo.git_folder().join(INDEX))?;
        index.file().write_all(&new_index)?;
        self.move_objects_into(&git_folder)?;
        let gitignore = self.gitignore.map(|one| one.write(self.root)).transpose()?;
        let old_index = match fs::read(existing.join(INDEX)) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(CantMake::from(error)),
        };
        let index = index.take_the_place_of(INDEX, old_index.as_deref())?;
        self.repo.set_head_of(existing, commit, you)?;
        index.keep();
        if let Some(gitignore) = gitignore {
            gitignore.keep();
        }
        Ok(())
    }

    fn move_objects_into(&self, git_folder: &Folder) -> Result<(), GitError> {
        let path = self.repo.git_folder().join(OBJECTS);
        let moved = || -> io::Result<()> {
            let from = Folder::open(&path)?;
            let to = git_folder.open_folder(OsStr::new(OBJECTS))?;
            for group in fs::read_dir(&path)? {
                let group = group?.file_name();
                match to.create_folder(&group) {
                    Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                        return Err(error);
                    }
                    _ => {}
                }
                let (from, to) = (from.open_folder(&group)?, to.open_folder(&group)?);
                for object in fs::read_dir(path.join(&group))? {
                    let object = object?.file_name();
                    match from.move_to_a_free_name(&object, &to, &object) {
                        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                            return Err(error);
                        }
                        _ => {}
                    }
                }
            }
            Ok(())
        };
        moved().map_err(GitError::Files)
    }
}
