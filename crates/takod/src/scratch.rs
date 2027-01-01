pub mod ceiling;
pub mod copy;
pub mod loss;
pub mod removal;
pub mod save_as;

use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use tako_protocol::RpcError;
use tako_protocol::session::THE_SCRATCH_FOLDER;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;

use crate::layout::FOLDER_MODE;
use crate::sessions::file::SessionFile;

pub const SCRATCH: &str = "scratch";

pub fn folder_of(home: &Path, session: &SessionId) -> PathBuf {
    home.join(SCRATCH).join(&session.0)
}

pub fn own_folder(home: &Path, file: &SessionFile) -> Option<PathBuf> {
    let folder = folder_of(home, &file.session);
    (file.has_scratch_folder && file.folders.contains(&folder)).then_some(folder)
}

pub fn is_the_repo_of(home: &Path, file: &SessionFile, repo: &RepoId) -> bool {
    let own = own_folder(home, file);
    own.is_some() && file.folder_of(repo) == own.as_deref()
}

pub fn is_taken(home: &Path, session: &SessionId) -> bool {
    !is_gone(&folder_of(home, session)) || removal::is_being_deleted(home, &session.0)
}

pub fn make(home: &Path, session: &SessionId) -> io::Result<PathBuf> {
    let every_scratch_folder = home.join(SCRATCH);
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(&every_scratch_folder)?;
    if !is_a_real_folder(&every_scratch_folder) {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    let folder = folder_of(home, session);
    DirBuilder::new().mode(FOLDER_MODE).create(&folder)?;
    Ok(folder)
}

pub fn make_again_if_gone(home: &Path, file: &SessionFile) -> io::Result<()> {
    if file.saving.is_some() {
        return Err(io::Error::other("tako moves its files"));
    }
    let is_ready = own_folder(home, file).is_none_or(|folder| is_in_place(home, &folder));
    if is_ready {
        return Ok(());
    }
    if !is_gone(&folder_of(home, &file.session)) {
        return Err(io::ErrorKind::NotADirectory.into());
    }
    make(home, &file.session).map(drop)
}

pub fn require(home: &Path, file: &SessionFile) -> Result<(), RpcError> {
    file.refuse_during_a_save()?;
    make_again_if_gone(home, file).map_err(|error| {
        let folder = folder_of(home, &file.session);
        tracing::warn!(%error, folder = %folder.display(), "can't use a scratch folder");
        RpcError::bad_folder(&folder)
    })
}

pub fn holds(home: &Path, folder: &Path) -> bool {
    folder.starts_with(home.join(SCRATCH)) || is_really_inside(home, folder)
}

pub fn name_in_a_sentence(home: &Path, folder: &Path) -> String {
    if holds(home, folder) {
        return THE_SCRATCH_FOLDER.to_string();
    }
    let name = folder.file_name().unwrap_or(folder.as_os_str());
    name.to_string_lossy().into_owned()
}

pub fn is_in_place(home: &Path, folder: &Path) -> bool {
    is_a_real_folder(&home.join(SCRATCH)) && is_a_real_folder(folder)
}

pub fn is_replaced(home: &Path, folder: &Path) -> bool {
    let every_scratch_folder = home.join(SCRATCH);
    let is_named_as_one = folder.parent() == Some(every_scratch_folder.as_path());
    is_named_as_one && !is_in_place(home, folder)
}

fn is_really_inside(home: &Path, folder: &Path) -> bool {
    match (fs::canonicalize(home), fs::canonicalize(folder)) {
        (Ok(home), Ok(folder)) => folder.starts_with(home.join(SCRATCH)),
        _ => false,
    }
}

fn is_a_real_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

fn is_gone(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

#[cfg(test)]
mod tests;
