use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_platform::files::{Folder, Mode, permissions_of};
use tako_protocol::scratch::WhyNotThere;
use tako_protocol::types::SessionId;

use super::copy::{self, Copied, NEW_FOLDER};
use super::{SCRATCH, folder_of, is_a_real_folder, is_gone};
use crate::folder_id;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saving {
    pub to: PathBuf,
    pub was_there: bool,
    pub mark: Mark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    inode: u64,
    made_at: u64,
}

#[derive(Debug)]
pub enum CantSaveAs {
    NotThere(WhyNotThere),
    Changed,
    Files(io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Rename,
    Copy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOff {
    BeforeTheMove,
    AfterTheMove,
}

pub struct Move {
    every_scratch_folder: PathBuf,
    name: OsString,
    parent: PathBuf,
    new_name: OsString,
    saving: Saving,
}

impl From<io::Error> for CantSaveAs {
    fn from(error: io::Error) -> CantSaveAs {
        CantSaveAs::Files(error)
    }
}

impl Mark {
    pub fn of(folder: &Path) -> Option<Mark> {
        let found = fs::symlink_metadata(folder).ok()?;
        found.is_dir().then(|| Mark::from(&found))
    }

    pub fn hash_in(&self, home: &Path, session: &SessionId) -> io::Result<String> {
        let real = fs::canonicalize(home)?.join(SCRATCH).join(&session.0);
        Ok(folder_id::hash(self.inode, self.made_at.into(), &real))
    }
}

impl From<&fs::Metadata> for Mark {
    fn from(folder: &fs::Metadata) -> Mark {
        use std::os::unix::fs::MetadataExt;

        let made_at = u64::try_from(folder_id::made_at(folder));
        Mark {
            inode: folder.ino(),
            made_at: made_at.unwrap_or_default(),
        }
    }
}

pub fn look_at(home: &Path, to: &Path) -> Result<(), CantSaveAs> {
    let (parent, name) = place_of(to)?;
    if is_inside(home, &parent) {
        return Err(CantSaveAs::NotThere(WhyNotThere::HoldsTako));
    }
    is_there(&parent.join(name)).map(drop)
}

impl Move {
    pub fn plan(home: &Path, session: &SessionId, to: &Path) -> Result<Move, CantSaveAs> {
        look_at(home, to)?;
        let (parent, new_name) = place_of(to)?;
        let every_scratch_folder = fs::canonicalize(home)?.join(SCRATCH);
        let mark = Mark::of(&every_scratch_folder.join(&session.0))
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotADirectory))?;
        Ok(Move {
            saving: Saving {
                to: to.to_path_buf(),
                was_there: is_there(&parent.join(&new_name))?,
                mark,
            },
            every_scratch_folder,
            name: OsString::from(&session.0),
            parent,
            new_name,
        })
    }

    pub fn saving(&self) -> &Saving {
        &self.saving
    }

    pub fn way(&self) -> io::Result<Way> {
        use std::os::unix::fs::MetadataExt;

        let (here, there) = (fs::metadata(self.old_place())?, fs::metadata(&self.parent)?);
        Ok(if here.dev() == there.dev() {
            Way::Rename
        } else {
            Way::Copy
        })
    }

    pub fn run(&self, way: Way) -> Result<Way, CantSaveAs> {
        if way == Way::Rename && self.rename()? {
            return Ok(Way::Rename);
        }
        self.copy().map(|()| Way::Copy)
    }

    fn rename(&self) -> Result<bool, CantSaveAs> {
        let from = Folder::open(&self.every_scratch_folder)?;
        let into = Folder::open(&self.parent)?;
        let old_mode = self.make_room(&into)?;
        let moved = from.move_to_a_free_name(&self.name, &into, &self.new_name);
        if let Err(error) = moved {
            give_back(&into, &self.new_name, old_mode);
            return match error.raw_os_error() {
                Some(libc::EXDEV | libc::ENOTSUP) => Ok(false),
                Some(libc::EEXIST) => Err(CantSaveAs::NotThere(WhyNotThere::NotEmpty)),
                _ => Err(CantSaveAs::Files(error)),
            };
        }
        if Mark::of(&self.new_place()).as_ref() != Some(&self.saving.mark) {
            into.move_to_a_free_name(&self.new_name, &from, &self.name)?;
            give_back(&into, &self.new_name, old_mode);
            return Err(CantSaveAs::Changed);
        }
        flush([&into, &from]);
        Ok(true)
    }

    fn make_room(&self, into: &Folder) -> Result<Option<Mode>, CantSaveAs> {
        if !self.saving.was_there {
            return Ok(None);
        }
        let there = into.open_folder(&self.new_name)?;
        let mode = mode_of(&there)?;
        into.remove_empty_folder(&self.new_name)
            .map_err(|error| match error.raw_os_error() {
                Some(libc::ENOTEMPTY | libc::EEXIST) => CantSaveAs::NotThere(WhyNotThere::NotEmpty),
                _ => CantSaveAs::Files(error),
            })?;
        Ok(Some(mode))
    }

    fn copy(&self) -> Result<(), CantSaveAs> {
        if !self.saving.was_there {
            let into = Folder::open(&self.parent)?;
            into.create_folder_with(&self.new_name, NEW_FOLDER)
                .map_err(|error| match error.raw_os_error() {
                    Some(libc::EEXIST) => CantSaveAs::NotThere(WhyNotThere::NotEmpty),
                    _ => CantSaveAs::Files(error),
                })?;
        }
        if !copy::names_nothing(&self.new_place())? {
            return Err(CantSaveAs::NotThere(WhyNotThere::NotEmpty));
        }
        let copied = self.copy_and_compare();
        if copied.is_err() {
            self.take_the_copy_back();
        }
        copied
    }

    fn copy_and_compare(&self) -> Result<(), CantSaveAs> {
        let (old, new) = (self.old_place(), self.new_place());
        copy::copy(&old, &new)?;
        if copy::is_the_same(&old, &new)? {
            Ok(())
        } else {
            Err(CantSaveAs::Changed)
        }
    }

    fn take_the_copy_back(&self) {
        take_back(&self.old_place(), &self.new_place(), self.saving.was_there);
    }

    pub fn undo(&self, way: Way) -> io::Result<()> {
        match way {
            Way::Copy => self.take_the_copy_back(),
            Way::Rename => {
                let from = Folder::open(&self.every_scratch_folder)?;
                let into = Folder::open(&self.parent)?;
                let _ = from.remove_empty_folder(&self.name);
                into.move_to_a_free_name(&self.new_name, &from, &self.name)?;
                if self.saving.was_there {
                    give_back(&into, &self.new_name, Some(NEW_FOLDER));
                }
                flush([&from, &into]);
            }
        }
        Ok(())
    }

    fn old_place(&self) -> PathBuf {
        self.every_scratch_folder.join(&self.name)
    }

    fn new_place(&self) -> PathBuf {
        self.parent.join(&self.new_name)
    }
}

pub fn left_off(saving: &Saving) -> LeftOff {
    if Mark::of(&saving.to).as_ref() == Some(&saving.mark) {
        LeftOff::AfterTheMove
    } else {
        LeftOff::BeforeTheMove
    }
}

pub fn undo_what_is_left(home: &Path, session: &SessionId, saving: &Saving) {
    let old = folder_of(home, session);
    if Mark::of(&old).as_ref() != Some(&saving.mark) {
        tracing::warn!(folder = %old.display(), "a scratch folder is gone, so tako leaves the place it was saved to alone");
        return;
    }
    if saving.was_there && is_gone(&saving.to) {
        let _ = fs::create_dir(&saving.to);
        return;
    }
    let (Ok(old), Ok(new)) = (fs::canonicalize(old), real_path_of(&saving.to)) else {
        return;
    };
    if is_a_real_folder(&new) {
        take_back(&old, &new, saving.was_there);
    }
}

pub fn delete_the_old_one(home: &Path, session: &SessionId, saved_in: &Path) -> io::Result<()> {
    let every_scratch_folder = fs::canonicalize(home)?.join(SCRATCH);
    let old = every_scratch_folder.join(&session.0);
    if is_gone(&old) {
        return Ok(());
    }
    copy::delete_what_is_also_in(&real_path_of(saved_in)?, &old, Copied::Whole)?;
    Folder::open(&every_scratch_folder)?.remove_empty_folder(OsStr::new(&session.0))
}

fn take_back(old: &Path, new: &Path, was_there: bool) {
    let deleted = copy::delete_what_is_also_in(old, new, Copied::MaybeInPart);
    if let Err(error) = deleted {
        tracing::warn!(%error, folder = %new.display(), "a copy of a scratch folder stays");
    }
    if !was_there {
        let _ = fs::remove_dir(new);
    }
}

fn give_back(into: &Folder, name: &OsStr, mode: Option<Mode>) {
    if let Some(mode) = mode
        && let Err(error) = into.create_folder_with(name, mode)
    {
        tracing::warn!(%error, "can't make an empty folder of yours again");
    }
}

fn flush(folders: [&Folder; 2]) {
    for folder in folders {
        if let Err(error) = folder.flush_the_disk() {
            tracing::warn!(%error, "can't flush a folder after a move");
        }
    }
}

fn mode_of(folder: &Folder) -> io::Result<Mode> {
    let mode = permissions_of(&folder.metadata()?);
    Mode::try_from(mode).map_err(io::Error::other)
}

fn place_of(to: &Path) -> Result<(PathBuf, OsString), CantSaveAs> {
    let is_plain = |part: Component<'_>| matches!(part, Component::RootDir | Component::Normal(_));
    let parts = (to.parent(), to.file_name());
    let (Some(parent), Some(name)) = parts else {
        return Err(CantSaveAs::NotThere(WhyNotThere::NotAFolder));
    };
    if !to.is_absolute() || !to.components().all(is_plain) {
        return Err(CantSaveAs::NotThere(WhyNotThere::NotAFolder));
    }
    let parent = fs::canonicalize(parent)?;
    if !parent.is_dir() {
        return Err(CantSaveAs::NotThere(WhyNotThere::NotAFolder));
    }
    Ok((parent, name.to_os_string()))
}

fn real_path_of(to: &Path) -> io::Result<PathBuf> {
    match place_of(to) {
        Ok((parent, name)) => Ok(parent.join(name)),
        Err(CantSaveAs::Files(error)) => Err(error),
        Err(_) => Err(io::ErrorKind::NotADirectory.into()),
    }
}

fn is_there(real: &Path) -> Result<bool, CantSaveAs> {
    match fs::symlink_metadata(real) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(CantSaveAs::Files(error)),
        Ok(found) if !found.is_dir() => Err(CantSaveAs::NotThere(WhyNotThere::NotAFolder)),
        Ok(_) if copy::names_nothing(real)? => Ok(true),
        Ok(_) => Err(CantSaveAs::NotThere(WhyNotThere::NotEmpty)),
    }
}

fn is_inside(home: &Path, folder: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    let mark = |path: &Path| {
        fs::metadata(path)
            .ok()
            .map(|found| (found.dev(), found.ino()))
    };
    let home = mark(home);
    home.is_some() && folder.ancestors().any(|above| mark(above) == home)
}

#[cfg(test)]
mod tests;
