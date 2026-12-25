use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use tako_platform::files::{Folder, Mode};

use super::CantMake;
use super::files::{FolderFiles, GITIGNORE, look};
use super::gitignore::{self, Gitignore};
use super::publish::Ready;
use crate::git::Git;
use crate::git::first_commit::{NewRepo, you};

const ONLY_YOU: Mode = 0o700;

static LAST_PLACE: AtomicU64 = AtomicU64::new(0);

pub struct Make<'a> {
    pub git: &'a Git,
    pub folder: &'a Path,
    pub leave_out: &'a [String],
    pub revision: &'a str,
}

struct Place<'a> {
    root: &'a Folder,
    name: OsString,
    path: PathBuf,
}

pub fn make(make: &Make) -> Result<(), CantMake> {
    let real = fs::canonicalize(make.folder)?;
    let found = look(make.git, &real, None)?;
    if found.revision != make.revision || !make.leaves_out_only(&found) {
        return Err(CantMake::Changed);
    }
    let root = Folder::open(&real)?;
    let place = Place::make(&root, &real)?;
    let has_changed =
        || look(make.git, &real, Some(&place.name)).map(|now| now.revision != make.revision);
    match make.build(&found, &real, &place, &has_changed) {
        Err(CantMake::Failed(error)) => match has_changed() {
            Ok(true) => Err(CantMake::Changed),
            _ => Err(CantMake::Failed(error)),
        },
        built => built,
    }
}

impl Make<'_> {
    fn leaves_out_only(&self, found: &FolderFiles) -> bool {
        let rows = found.rows();
        let is_a_row = |path: &String| rows.iter().any(|row| row.path == *path);
        self.leave_out.iter().all(is_a_row)
    }

    fn build(
        &self,
        found: &FolderFiles,
        real: &Path,
        place: &Place,
        has_changed: &dyn Fn() -> Result<bool, CantMake>,
    ) -> Result<(), CantMake> {
        let existing = found.repo.git_folder()?;
        let repo = NewRepo::make(self.git, real, &place.path, existing)?;
        let config = existing.unwrap_or(repo.git_folder());
        let you = you(self.git, config, real)?.ok_or(CantMake::NoNameInGit)?;
        let gitignore = Gitignore::with(place.root, &gitignore::lines(found, self.leave_out))?;
        let mut files = self.files_to_commit(found);
        let leaves_out_gitignore = self.leave_out.iter().any(|row| row == GITIGNORE);
        let writes_gitignore = gitignore.as_ref().filter(|_| !leaves_out_gitignore);
        if writes_gitignore.is_some() {
            files.retain(|path| path != Path::new(GITIGNORE));
        }
        repo.add(&files)?;
        if let Some(gitignore) = writes_gitignore {
            repo.add_gitignore(&gitignore.text)?;
            files.push(PathBuf::from(GITIGNORE));
        }
        let mut added = repo.added()?;
        added.sort();
        files.sort();
        if added != files {
            return Err(CantMake::Changed);
        }
        let commit = repo.commit(&you)?;
        if existing.is_none() {
            repo.set_head(&commit, &you)?;
        }
        if has_changed()? {
            return Err(CantMake::Changed);
        }
        let ready = Ready {
            root: place.root,
            place: &place.root.open_folder(&place.name)?,
            repo: &repo,
            gitignore: gitignore.as_ref(),
        };
        match existing {
            Some(existing) => ready.in_your_repo(existing, &commit, &you),
            None => ready.as_a_new_repo(),
        }
    }

    fn files_to_commit(&self, found: &FolderFiles) -> Vec<PathBuf> {
        found
            .files
            .iter()
            .filter(|file| !self.leave_out.contains(&file.row_path()))
            .map(|file| file.path.clone())
            .collect()
    }
}

impl<'a> Place<'a> {
    fn make(root: &'a Folder, real: &Path) -> io::Result<Place<'a>> {
        let number = LAST_PLACE.fetch_add(1, Ordering::Relaxed);
        let name = OsString::from(format!(".tako-new-repo-{}-{number}", process::id()));
        root.create_folder_with(OsStr::new(&name), ONLY_YOU)?;
        Ok(Place {
            root,
            path: real.join(&name),
            name,
        })
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.path) {
            tracing::warn!(%error, "can't remove the folder tako made a repo in");
        }
    }
}
