use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{fs, io, process};

use tako_platform::files::{Access, Folder, copy_permissions};

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

pub struct NotePlace {
    pub folder: Folder,
    pub file: OsString,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    IsAnError,
    IsMade,
}

pub fn find(home: &Path, path_in_home: &str, missing: Missing) -> io::Result<NotePlace> {
    let mut parts = path_in_home.split('/').map(OsStr::new);
    let file = parts.next_back().unwrap_or_default().to_os_string();
    let mut folder = Folder::open(&fs::canonicalize(home)?)?;
    for part in parts {
        folder = match folder.open_folder(part) {
            Err(error) if error.kind() == io::ErrorKind::NotFound && missing == Missing::IsMade => {
                folder.create_folder(part)?;
                folder.open_folder(part)?
            }
            opened => opened?,
        };
    }
    Ok(NotePlace { folder, file })
}

impl NotePlace {
    pub fn replace(&self, contents: &[u8]) -> io::Result<()> {
        let old = self.folder.open_file(&self.file, Access::Read)?;
        let number = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
        let temp = OsString::from(format!(".tako-note-{}-{number}", process::id()));
        let mut new = self.folder.create_file(&temp)?;
        let written = new
            .write_all(contents)
            .and_then(|()| copy_permissions(&old, &new))
            .and_then(|()| new.sync_all())
            .and_then(|()| self.folder.rename(&temp, &self.file));
        if written.is_err() {
            self.folder.remove(&temp).ok();
        }
        written
    }
}
