use std::fs;
use std::path::Path;

use tako_platform::files::Access;

use super::{
    CantSave, DiskFile, OldFile, folder_and_name, read_all, stop_if_changed, why_the_save_fails,
};
use crate::editor::folders::SessionFolders;
use crate::editor::text::Format;

const READ_BY_ALL: u32 = 0o644;

impl DiskFile {
    pub fn hash(&self) -> String {
        self.hash.to_hex().to_string()
    }

    pub fn new_at(path: &Path, folders: &SessionFolders) -> DiskFile {
        DiskFile {
            path: path.to_path_buf(),
            place: folders.place_of(path),
            size: 0,
            asked_path: path.to_path_buf(),
            hash: blake3::hash(&[]),
            format: Format::OF_A_NEW_FILE,
            permissions: READ_BY_ALL,
        }
    }

    pub fn moved_to(&self, path: &Path, folders: &SessionFolders) -> DiskFile {
        DiskFile {
            path: path.to_path_buf(),
            place: folders.place_of(path),
            asked_path: path.to_path_buf(),
            ..self.clone()
        }
    }
}

pub fn can_write(file: &DiskFile, folders: &SessionFolders) -> Result<(), CantSave> {
    the_same_file(file, folders).map(drop)
}

pub fn remove(file: &DiskFile, folders: &SessionFolders) -> Result<(), CantSave> {
    let old = the_same_file(file, folders)?;
    let (folder, name) = folder_and_name(&file.path)?;
    stop_if_changed(&folder, name, &old)?;
    folder.remove(name)?;
    folder.flush().ok();
    Ok(())
}

fn the_same_file(file: &DiskFile, folders: &SessionFolders) -> Result<OldFile, CantSave> {
    let path = fs::canonicalize(&file.path)?;
    if path != file.path {
        return Err(CantSave::ChangedOnDisk);
    }
    folders.place_of(&path).ok_or(CantSave::OutsideTheSession)?;
    let (folder, name) = folder_and_name(&path)?;
    let mut opened = folder
        .open_file(name, Access::ReadAndWrite)
        .map_err(|error| why_the_save_fails(&error, &folder, name))?;
    let before = opened.metadata()?;
    let bytes = read_all(&mut opened)?;
    if !before.is_file() || blake3::hash(&bytes) != file.hash {
        return Err(CantSave::ChangedOnDisk);
    }
    Ok(OldFile {
        file: opened,
        before,
        bytes,
    })
}
