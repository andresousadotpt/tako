use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU32, Ordering};

use tako_platform::files::{self, Access, Folder};

use crate::editor::folders::{Place, SessionFolders};
use crate::editor::text::{Format, NotText, Text};

const BIGGEST_FILE: u64 = 20 * 1024 * 1024;
const ATTEMPTS_AT_A_NAME: u32 = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskFile {
    pub path: PathBuf,
    pub place: Option<Place>,
    pub size: u64,
    asked_path: PathBuf,
    hash: blake3::Hash,
    format: Format,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CantOpen {
    pub path: PathBuf,
    pub place: Option<Place>,
    pub size: Option<u64>,
    pub reason: WhyNot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WhyNot {
    Binary,
    OtherEncoding,
    TooBig,
    NotAFile,
    NotThere,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CantSave {
    ChangedOnDisk,
    DeletedOnDisk,
    OutsideTheSession,
    PermissionDenied,
    BlockedByMacOs,
    StoppedHalfway { old_text_is_in: String },
    Failed(String),
}

impl DiskFile {
    pub fn has_the_text_of(&self, other: &DiskFile) -> bool {
        (self.hash, &self.place) == (other.hash, &other.place)
    }
}

pub fn open(
    asked_path: &Path,
    folders: &SessionFolders,
) -> Result<(DiskFile, String), Box<CantOpen>> {
    let cant_open = |path: &Path, place: Option<Place>, size, reason| {
        Box::new(CantOpen {
            path: path.to_path_buf(),
            place,
            size,
            reason,
        })
    };
    let path = fs::canonicalize(asked_path)
        .map_err(|error| cant_open(asked_path, None, None, why_not(&error)))?;
    let place = folders.place_of(&path);
    let refuse = |size, reason| cant_open(&path, place.clone(), size, reason);
    let mut file = folder_and_name(&path)
        .and_then(|(folder, name)| folder.open_file(name, Access::Read))
        .map_err(|error| refuse(None, why_not(&error)))?;
    let metadata = file
        .metadata()
        .map_err(|error| refuse(None, why_not(&error)))?;
    if !metadata.is_file() {
        return Err(refuse(None, WhyNot::NotAFile));
    }
    let bytes = read_all(&mut file).map_err(|error| refuse(None, why_not(&error)))?;
    let size = metadata.len().max(bytes.len() as u64);
    if size > BIGGEST_FILE {
        return Err(refuse(Some(size), WhyNot::TooBig));
    }
    let hash = blake3::hash(&bytes);
    let Text { text, format } = Text::read(bytes).map_err(|not_text| {
        let reason = match not_text {
            NotText::Binary => WhyNot::Binary,
            NotText::OtherEncoding => WhyNot::OtherEncoding,
        };
        refuse(Some(size), reason)
    })?;
    let opened = DiskFile {
        path,
        place,
        size,
        asked_path: asked_path.to_path_buf(),
        hash,
        format,
    };
    Ok((opened, text))
}

pub fn save(file: &DiskFile, text: &str, folders: &SessionFolders) -> Result<DiskFile, CantSave> {
    let path = fs::canonicalize(&file.asked_path)?;
    let place = folders.place_of(&path).ok_or(CantSave::OutsideTheSession)?;
    if path != file.path {
        return Err(CantSave::ChangedOnDisk);
    }
    let (folder, name) = folder_and_name(&path)?;
    let mut old = folder
        .open_file(name, Access::ReadAndWrite)
        .map_err(|error| why_the_save_fails(&error, &folder, name))?;
    if !old.metadata()?.is_file() {
        return Err(CantSave::ChangedOnDisk);
    }
    let old_bytes = read_all(&mut old)?;
    let new_bytes = file.format.bytes_of(text);
    let saved = DiskFile {
        place: Some(place),
        size: new_bytes.len() as u64,
        hash: blake3::hash(&new_bytes),
        ..file.clone()
    };
    let hash_on_disk = blake3::hash(&old_bytes);
    if hash_on_disk == saved.hash {
        return Ok(saved);
    }
    if hash_on_disk != file.hash {
        return Err(CantSave::ChangedOnDisk);
    }
    write(&folder, name, &mut old, &old_bytes, &new_bytes)?;
    Ok(saved)
}

fn write(
    folder: &Folder,
    name: &OsStr,
    old: &mut File,
    old_bytes: &[u8],
    new_bytes: &[u8],
) -> Result<(), CantSave> {
    let (temporary_name, temporary) = create_temporary(folder)?;
    let has_other_names = old.metadata()?.nlink() > 1;
    let written = if has_other_names || files::copy_permissions(old, &temporary).is_err() {
        write_in_place(&temporary_name, temporary, old, old_bytes, new_bytes)
    } else {
        write_and_rename(folder, name, &temporary_name, temporary, old, new_bytes)
    };
    if !matches!(written, Err(CantSave::StoppedHalfway { .. })) {
        folder.remove(&temporary_name).ok();
    }
    written?;
    folder.flush().ok();
    Ok(())
}

fn write_and_rename(
    folder: &Folder,
    name: &OsStr,
    temporary_name: &OsStr,
    mut temporary: File,
    old: &File,
    new_bytes: &[u8],
) -> Result<(), CantSave> {
    temporary.write_all(new_bytes)?;
    temporary.sync_all()?;
    if !is_still_there(folder, name, old)? {
        return Err(CantSave::ChangedOnDisk);
    }
    folder.rename(temporary_name, name)?;
    Ok(())
}

fn write_in_place(
    copys_name: &OsStr,
    mut copy_of_the_old: File,
    file: &mut File,
    old_bytes: &[u8],
    new_bytes: &[u8],
) -> Result<(), CantSave> {
    copy_of_the_old.write_all(old_bytes)?;
    copy_of_the_old.sync_all()?;
    if let Err(error) = replace_content(file, new_bytes) {
        replace_content(file, old_bytes).map_err(|_| CantSave::StoppedHalfway {
            old_text_is_in: copys_name.to_string_lossy().into_owned(),
        })?;
        return Err(error.into());
    }
    Ok(())
}

fn replace_content(file: &mut File, bytes: &[u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(0))?;
    file.write_all(bytes)?;
    file.set_len(bytes.len() as u64)?;
    file.sync_all()
}

fn is_still_there(folder: &Folder, name: &OsStr, old: &File) -> io::Result<bool> {
    let now = folder.open_file(name, Access::Read)?.metadata()?;
    let old = old.metadata()?;
    Ok((now.dev(), now.ino()) == (old.dev(), old.ino())
        && now.len() == old.len()
        && now.modified()? == old.modified()?)
}

fn create_temporary(folder: &Folder) -> io::Result<(OsString, File)> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let mut last_error = io::Error::from(io::ErrorKind::AlreadyExists);
    for _ in 0..ATTEMPTS_AT_A_NAME {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = OsString::from(format!(".tako-save-{}-{number}", process::id()));
        match folder.create_file(&name) {
            Ok(file) => return Ok((name, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last_error = error,
            Err(error) => return Err(error),
        }
    }
    Err(last_error)
}

fn read_all(file: &mut File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(BIGGEST_FILE + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn folder_and_name(path: &Path) -> io::Result<(Folder, &OsStr)> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::from(io::ErrorKind::IsADirectory));
    };
    Ok((Folder::open(folder)?, name))
}

fn why_not(error: &io::Error) -> WhyNot {
    match error.kind() {
        io::ErrorKind::NotFound => WhyNot::NotThere,
        io::ErrorKind::IsADirectory => WhyNot::NotAFile,
        _ => WhyNot::Failed(shown_error(error)),
    }
}

fn why_the_save_fails(error: &io::Error, folder: &Folder, name: &OsStr) -> CantSave {
    let is_locked = || {
        folder
            .open_file(name, Access::Read)
            .is_ok_and(|file| files::is_locked(&file))
    };
    if error.raw_os_error() == Some(libc::EPERM) && is_locked() {
        return CantSave::PermissionDenied;
    }
    CantSave::from(error)
}

pub fn shown_error(error: &io::Error) -> String {
    let shown = error.to_string();
    let without_code = shown.split(" (os error").next().unwrap_or(&shown);
    without_code.to_lowercase()
}

impl From<&io::Error> for CantSave {
    fn from(error: &io::Error) -> CantSave {
        match error.raw_os_error() {
            Some(libc::ENOENT) => CantSave::DeletedOnDisk,
            Some(libc::EACCES) => CantSave::PermissionDenied,
            Some(libc::EPERM) => CantSave::BlockedByMacOs,
            Some(libc::ELOOP) => CantSave::ChangedOnDisk,
            _ => CantSave::Failed(shown_error(error)),
        }
    }
}

impl From<io::Error> for CantSave {
    fn from(error: io::Error) -> CantSave {
        CantSave::from(&error)
    }
}

#[cfg(test)]
mod tests;
