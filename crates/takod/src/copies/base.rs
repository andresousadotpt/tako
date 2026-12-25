use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, Metadata};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::listing::Listing;

const COMMIT: u8 = b'c';
const AT: u8 = b't';
const NOT_COPIED: u8 = b'n';
const FOLDER: u8 = b'f';
const COPIED_FILE: u8 = b'i';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    at: SystemTime,
    copied: Vec<PathBuf>,
    left_out: Vec<PathBuf>,
    folders: Vec<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct AtTheBase {
    commit: String,
    at: SystemTime,
    not_copied: HashSet<PathBuf>,
    folders: HashSet<PathBuf>,
    copied_files: HashSet<u64>,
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

    pub fn at_the_base(self, folder: &Path, commit: &str) -> io::Result<AtTheBase> {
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
        let copied = copied.iter();
        let copied = copied.filter_map(|path| fs::symlink_metadata(folder.join(path)).ok());
        Ok(AtTheBase {
            commit: commit.to_string(),
            at: self.at,
            copied_files: copied.map(|metadata| metadata.ino()).collect(),
            not_copied,
            folders,
        })
    }
}

impl AtTheBase {
    pub fn read(place: &Path, commit: &str) -> Option<AtTheBase> {
        let bytes = fs::read(place).ok()?;
        AtTheBase::parse(&bytes).filter(|read| read.commit == commit)
    }

    pub fn write(&self, place: &Path) -> io::Result<()> {
        let parent = place.parent().unwrap_or(place);
        let mut written = tempfile::NamedTempFile::new_in(parent)?;
        written.write_all(&self.to_bytes())?;
        written.persist(place)?;
        Ok(())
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

    fn to_bytes(&self) -> Vec<u8> {
        let since = self.at.duration_since(UNIX_EPOCH).unwrap_or_default();
        let mut bytes = Vec::new();
        let mut add = |kind: u8, value: &[u8]| {
            bytes.push(kind);
            bytes.extend_from_slice(value);
            bytes.push(0);
        };
        add(COMMIT, self.commit.as_bytes());
        add(AT, since.as_nanos().to_string().as_bytes());
        for path in &self.not_copied {
            add(NOT_COPIED, path.as_os_str().as_bytes());
        }
        for path in &self.folders {
            add(FOLDER, path.as_os_str().as_bytes());
        }
        for file in &self.copied_files {
            add(COPIED_FILE, file.to_string().as_bytes());
        }
        bytes
    }

    fn parse(bytes: &[u8]) -> Option<AtTheBase> {
        let (mut commit, mut at) = (None, None);
        let (mut not_copied, mut folders) = (HashSet::new(), HashSet::new());
        let mut copied_files = HashSet::new();
        for line in bytes.strip_suffix(&[0])?.split(|byte| *byte == 0) {
            let (kind, value) = line.split_first()?;
            let path = || PathBuf::from(OsStr::from_bytes(value));
            let text = || std::str::from_utf8(value).ok();
            match *kind {
                COMMIT => commit = Some(text()?.to_string()),
                AT => at = Some(Duration::from_nanos(text()?.parse().ok()?)),
                NOT_COPIED => drop(not_copied.insert(path())),
                FOLDER => drop(folders.insert(path())),
                COPIED_FILE => drop(copied_files.insert(text()?.parse().ok()?)),
                _ => return None,
            }
        }
        Some(AtTheBase {
            commit: commit?,
            at: UNIX_EPOCH + at?,
            not_copied,
            folders,
            copied_files,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_wrote_and_only_for_its_commit() {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect();
        let written = AtTheBase {
            commit: "9f2c1e0".to_string(),
            at: UNIX_EPOCH + Duration::from_nanos(1_787_300_000_123_456_789),
            not_copied: paths(&[".env", "a\nb", "node_modules"]),
            folders: paths(&["", "week-1"]),
            copied_files: HashSet::from([7, u64::MAX]),
        };
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path().join("base");
        written.write(&place).unwrap();
        assert_eq!(AtTheBase::read(&place, "9f2c1e0"), Some(written));
        assert_eq!(AtTheBase::read(&place, "0000000"), None);
        fs::write(&place, "c9f2c1e0\0?\0").unwrap();
        assert_eq!(AtTheBase::read(&place, "9f2c1e0"), None);
    }
}
