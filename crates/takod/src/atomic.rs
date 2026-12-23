use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const NEW_FILE_MODE: u32 = 0o600;

static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub struct PreparedFile {
    temp: PathBuf,
    target: PathBuf,
}

impl PreparedFile {
    pub fn put_in_place(self) -> io::Result<()> {
        fs::rename(&self.temp, &self.target)
    }
}

impl Drop for PreparedFile {
    fn drop(&mut self) {
        remove_quietly(&self.temp);
    }
}

pub fn prepare_file(path: &Path, contents: &[u8]) -> io::Result<PreparedFile> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mode = existing_mode(&target).unwrap_or(NEW_FILE_MODE);
    let temp = write_temp_file(&target, contents, mode)?;
    Ok(PreparedFile { temp, target })
}

pub fn replace_file(path: &Path, contents: &[u8]) -> io::Result<()> {
    prepare_file(path, contents)?.put_in_place()
}

pub fn create_if_missing(path: &Path, contents: &[u8]) -> io::Result<bool> {
    let temp = write_temp_file(path, contents, NEW_FILE_MODE)?;
    let linked = fs::hard_link(&temp, path);
    remove_quietly(&temp);
    match linked {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(error) => Err(error),
    }
}

fn write_temp_file(target: &Path, contents: &[u8], mode: u32) -> io::Result<PathBuf> {
    let temp = temp_path(target);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&temp)?;
    let written = file
        .set_permissions(Permissions::from_mode(mode))
        .and_then(|()| file.write_all(contents))
        .and_then(|()| file.sync_all());
    written.inspect_err(|_| remove_quietly(&temp))?;
    Ok(temp)
}

fn temp_path(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let number = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
    target.with_file_name(format!(".{name}.{}-{number}.tmp", std::process::id()))
}

fn existing_mode(path: &Path) -> Option<u32> {
    let metadata = fs::metadata(path).ok()?;
    Some(metadata.permissions().mode() & 0o7777)
}

fn remove_quietly(path: &Path) {
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::MetadataExt;

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().mode() & 0o777
    }

    fn file_count(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn creates_a_missing_file_0600() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("mcp.json");
        assert!(create_if_missing(&path, b"{}").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"{}");
        assert_eq!(mode(&path), NEW_FILE_MODE);
        assert_eq!(file_count(folder.path()), 1);
    }

    #[test]
    fn never_overwrites_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("mcp.json");
        fs::write(&path, b"mine").unwrap();
        assert!(!create_if_missing(&path, b"{}").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"mine");
        assert_eq!(file_count(folder.path()), 1);
    }

    #[test]
    fn replace_keeps_the_mode_and_leaves_no_temp_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.yaml");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o640)).unwrap();
        replace_file(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(mode(&path), 0o640);
        assert_eq!(file_count(folder.path()), 1);
    }

    #[test]
    fn a_prepared_file_changes_nothing_until_you_put_it_in_place() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.yaml");
        fs::write(&path, b"old").unwrap();
        drop(prepare_file(&path, b"new").unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(file_count(folder.path()), 1);
        prepare_file(&path, b"new").unwrap().put_in_place().unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(file_count(folder.path()), 1);
    }

    #[test]
    fn replace_writes_through_a_symlink() {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("real.yaml");
        let link = folder.path().join("settings.yaml");
        fs::write(&real, b"old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        replace_file(&link, b"new").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(&real).unwrap(), b"new");
    }
}
