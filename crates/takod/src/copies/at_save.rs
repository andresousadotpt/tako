use std::collections::{BTreeMap, HashSet};
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tako_platform::files::Mode;

use super::listing::Listing;
use super::record::{self, Record};

const COMMIT: u8 = b'c';
const AT: u8 = b't';
const NOT_COPIED: u8 = b'n';
const FOLDER: u8 = b'f';
const COPIED_FILE: u8 = b'i';
const MODE: u8 = b'm';
const PRIVATE: u8 = b'p';
const PERMISSIONS: u32 = 0o777;
const OTHERS_READ: u32 = 0o004;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    at: SystemTime,
    copied: Vec<PathBuf>,
    left_out: Vec<PathBuf>,
    folders: Vec<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FolderAtSave {
    commit: String,
    at: SystemTime,
    not_copied: HashSet<PathBuf>,
    folders: HashSet<PathBuf>,
    copied_files: HashSet<u64>,
    private: BTreeMap<PathBuf, Mode>,
}

impl Seen {
    pub fn of(at: SystemTime, listing: &Listing) -> Seen {
        let left_out = listing.left_out.iter();
        Seen {
            at,
            copied: listing.copied.clone(),
            left_out: left_out.map(|one| one.path.clone()).collect(),
            folders: listing.folders.clone(),
        }
    }

    pub fn at_save(self, folder: &Path, commit: &str) -> io::Result<FolderAtSave> {
        let folders: HashSet<PathBuf> = self.folders.into_iter().collect();
        let copied: HashSet<PathBuf> = self.copied.into_iter().collect();
        let mut not_copied: HashSet<PathBuf> = self.left_out.into_iter().collect();
        for inside in &folders {
            for entry in fs::read_dir(folder.join(inside))? {
                let path = inside.join(entry?.file_name());
                if !folders.contains(&path) && !copied.contains(&path) {
                    not_copied.insert(path);
                }
            }
        }
        let mut copied_files = HashSet::new();
        let mut private = BTreeMap::new();
        for path in copied.iter().chain(&folders) {
            let Ok(metadata) = fs::symlink_metadata(folder.join(path)) else {
                continue;
            };
            if !metadata.is_dir() {
                copied_files.insert(metadata.ino());
            }
            let mode = metadata.mode() & PERMISSIONS;
            if !metadata.is_symlink() && mode & OTHERS_READ == 0 {
                private.insert(path.clone(), Mode::try_from(mode).unwrap_or_default());
            }
        }
        Ok(FolderAtSave {
            commit: commit.to_string(),
            at: self.at,
            not_copied,
            folders,
            copied_files,
            private,
        })
    }
}

impl FolderAtSave {
    pub fn read(place: &Path, commit: &str) -> Option<FolderAtSave> {
        let bytes = fs::read(place).ok()?;
        FolderAtSave::parse(&bytes).filter(|read| read.commit == commit)
    }

    pub fn was_not_copied(&self, path: &Path) -> bool {
        path.ancestors().any(|part| self.not_copied.contains(part))
    }

    pub fn had_folder(&self, path: &Path) -> bool {
        self.folders.contains(path) || self.was_not_copied(path)
    }

    pub fn has_a_copy_of(&self, file: &Metadata) -> bool {
        self.copied_files.contains(&file.ino()) || file.created().is_ok_and(|made| made >= self.at)
    }

    pub fn private_mode_of(&self, path: &Path) -> Option<Mode> {
        self.private.get(path).copied()
    }

    pub fn write(&self, place: &Path) -> io::Result<()> {
        let since = self.at.duration_since(UNIX_EPOCH).unwrap_or_default();
        let mut record = Record::default();
        record.add(COMMIT, self.commit.as_bytes());
        record.add(AT, since.as_nanos().to_string().as_bytes());
        for path in &self.not_copied {
            record.add_path(NOT_COPIED, path);
        }
        for path in &self.folders {
            record.add_path(FOLDER, path);
        }
        for file in &self.copied_files {
            record.add(COPIED_FILE, file.to_string().as_bytes());
        }
        for (path, mode) in &self.private {
            record.add(MODE, format!("{mode:o}").as_bytes());
            record.add_path(PRIVATE, path);
        }
        record.write(place)
    }

    fn parse(bytes: &[u8]) -> Option<FolderAtSave> {
        let (mut commit, mut at, mut mode) = (None, None, None);
        let (mut not_copied, mut folders) = (HashSet::new(), HashSet::new());
        let (mut copied_files, mut private) = (HashSet::new(), BTreeMap::new());
        for (kind, value) in record::lines(bytes)? {
            let path = || record::path(value);
            let text = || record::text(value);
            match kind {
                COMMIT => commit = Some(text()?.to_string()),
                AT => at = Some(Duration::from_nanos(text()?.parse().ok()?)),
                NOT_COPIED => drop(not_copied.insert(path())),
                FOLDER => drop(folders.insert(path())),
                COPIED_FILE => drop(copied_files.insert(text()?.parse().ok()?)),
                MODE => mode = Some(Mode::from_str_radix(text()?, 8).ok()?),
                PRIVATE => drop(private.insert(path(), mode?)),
                _ => return None,
            }
        }
        Some(FolderAtSave {
            commit: commit?,
            at: UNIX_EPOCH + at?,
            not_copied,
            folders,
            copied_files,
            private,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote_and_only_for_its_commit() {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect();
        let written = FolderAtSave {
            commit: "9f2c1e0".to_string(),
            at: UNIX_EPOCH + Duration::from_nanos(1_787_300_000_123_456_789),
            not_copied: paths(&[".env", "a\nb", "node_modules"]),
            folders: paths(&["", "week-1"]),
            copied_files: HashSet::from([7, u64::MAX]),
            private: BTreeMap::from([
                (PathBuf::from("a"), 0o600),
                (PathBuf::from("week-1"), 0o700),
            ]),
        };
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("base");
        written.write(&place).unwrap();
        assert_eq!(FolderAtSave::read(&place, "9f2c1e0"), Some(written));
        assert_eq!(FolderAtSave::read(&place, "0000000"), None);
        fs::write(&place, "c9f2c1e0\0?\0").unwrap();
        assert_eq!(FolderAtSave::read(&place, "9f2c1e0"), None);
    }
}
