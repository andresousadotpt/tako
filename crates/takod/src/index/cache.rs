use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use crate::layout::FOLDER_MODE;
use crate::meaning;
use crate::usage;

pub const INDEX_FORMAT: u32 = 1;
pub const CACHE_NAME: &str = "tako";
pub const VERSION_FILE: &str = "version";
pub const DATABASE_FILE: &str = "tako.db";
pub const CODE_FOLDER: &str = "code";
pub const REBUILD_FOLDER: &str = "rebuild";
pub const OLD_FOLDER: &str = "old";
const DATABASE_SIDE_FILES: [&str; 2] = ["tako.db-wal", "tako.db-shm"];

pub fn mac_cache_folder(user_home: &Path) -> PathBuf {
    user_home.join("Library/Caches").join(CACHE_NAME)
}

pub fn xdg_cache_folder(user_home: &Path, xdg_cache_home: Option<OsString>) -> PathBuf {
    match xdg_cache_home.map(PathBuf::from) {
        Some(folder) if folder.is_absolute() => folder.join(CACHE_NAME),
        _ => user_home.join(".cache").join(CACHE_NAME),
    }
}

#[derive(Debug, Clone)]
pub struct CacheFolder {
    path: PathBuf,
}

impl CacheFolder {
    pub fn new(path: PathBuf) -> CacheFolder {
        CacheFolder { path }
    }

    pub fn database(&self) -> PathBuf {
        self.path.join(DATABASE_FILE)
    }

    pub fn code(&self) -> PathBuf {
        self.path.join(CODE_FOLDER)
    }

    pub fn rebuild(&self) -> CacheFolder {
        CacheFolder::new(self.path.join(REBUILD_FOLDER))
    }

    fn old(&self) -> PathBuf {
        self.path.join(OLD_FOLDER)
    }

    fn version_file(&self) -> PathBuf {
        self.path.join(VERSION_FILE)
    }

    pub fn has_current_format(&self) -> bool {
        fs::read_to_string(self.version_file())
            .is_ok_and(|text| text.trim() == INDEX_FORMAT.to_string())
    }

    pub fn create(&self) -> io::Result<()> {
        create_private_folder(&self.path)?;
        create_private_folder(&self.code())?;
        fs::write(self.version_file(), format!("{INDEX_FORMAT}\n"))
    }

    pub fn clear(&self) -> io::Result<()> {
        if self.path.exists() {
            for entry in fs::read_dir(&self.path)? {
                let entry = entry?;
                if !is_kept(&entry.file_name()) {
                    remove_any(&entry.path())?;
                }
            }
        }
        Ok(())
    }

    pub fn remove_leftovers(&self) -> io::Result<()> {
        remove_any(&self.rebuild().path)?;
        remove_any(&self.old())
    }

    pub fn swap_in(&self, rebuilt: &CacheFolder) -> io::Result<()> {
        let old = self.old();
        remove_any(&old)?;
        create_private_folder(&old)?;
        for name in live_names() {
            move_if_present(&self.path.join(name), &old.join(name))?;
        }
        for name in live_names().into_iter().rev() {
            move_if_present(&rebuilt.path.join(name), &self.path.join(name))?;
        }
        remove_any(&rebuilt.path)?;
        remove_any(&old)
    }
}

fn is_kept(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    name == meaning::MODELS_FOLDER
        || name.starts_with(meaning::DATABASE_FILE)
        || name.starts_with(usage::DATABASE_FILE)
}

fn live_names() -> Vec<&'static str> {
    let mut names = vec![VERSION_FILE, DATABASE_FILE];
    names.extend(DATABASE_SIDE_FILES);
    names.push(CODE_FOLDER);
    names
}

fn move_if_present(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

pub fn create_private_folder(path: &Path) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(path)
}

fn remove_any(path: &Path) -> io::Result<()> {
    let removed = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match removed {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_cache_is_in_library_caches() {
        let folder = mac_cache_folder(Path::new("/Users/example"));
        assert_eq!(folder, Path::new("/Users/example/Library/Caches/tako"));
    }

    #[test]
    fn the_linux_cache_follows_xdg_cache_home() {
        let home = Path::new("/home/example");
        assert_eq!(
            xdg_cache_folder(home, Some("/srv/cache".into())),
            Path::new("/srv/cache/tako")
        );
        assert_eq!(
            xdg_cache_folder(home, None),
            Path::new("/home/example/.cache/tako")
        );
        assert_eq!(
            xdg_cache_folder(home, Some("relative".into())),
            Path::new("/home/example/.cache/tako")
        );
    }

    #[test]
    fn a_new_cache_has_the_current_format() {
        let temp = tempfile::tempdir().unwrap();
        let cache = CacheFolder::new(temp.path().join("tako"));
        assert!(!cache.has_current_format());
        cache.create().unwrap();
        assert!(cache.has_current_format());
        fs::write(cache.version_file(), "999\n").unwrap();
        assert!(!cache.has_current_format());
    }

    #[test]
    fn swap_in_replaces_every_live_file() {
        let temp = tempfile::tempdir().unwrap();
        let cache = CacheFolder::new(temp.path().join("tako"));
        cache.create().unwrap();
        fs::write(cache.database(), "old").unwrap();
        let rebuilt = cache.rebuild();
        rebuilt.create().unwrap();
        fs::write(rebuilt.database(), "new").unwrap();
        cache.swap_in(&rebuilt).unwrap();
        assert_eq!(fs::read_to_string(cache.database()).unwrap(), "new");
        assert!(cache.has_current_format());
        assert!(!rebuilt.path.exists());
        assert!(!cache.old().exists());
    }
}
