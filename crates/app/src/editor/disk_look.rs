use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use gpui_component::Rope;

use crate::editor::disk_edits::DiskEdits;
use crate::editor::file_store::{self, CantOpen, DiskFile, WhyNot};
use crate::editor::folders::SessionFolders;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    id: (u64, u64),
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskText {
    pub disk: DiskFile,
    pub text: String,
    pub edits: DiskEdits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    NothingNew,
    Text(Box<DiskText>),
    CantEdit(Box<CantOpen>),
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub stamp: Option<Stamp>,
    pub seen: Seen,
}

pub fn look(file: &DiskFile, last: Option<Stamp>, folders: &SessionFolders, now: &Rope) -> Look {
    let nothing_new = Look {
        stamp: last,
        seen: Seen::NothingNew,
    };
    let stamp = match stamp_of(&file.path) {
        Err(error) if is_gone(&error) => {
            return Look {
                stamp: None,
                seen: Seen::Deleted,
            };
        }
        Err(_) => return nothing_new,
        Ok(stamp) if Some(stamp) == last => return nothing_new,
        Ok(stamp) => stamp,
    };
    let opened = file_store::open(&file.path, folders);
    let changed_while_reading = stamp_of(&file.path).ok() != Some(stamp);
    if changed_while_reading {
        return nothing_new;
    }
    Look {
        stamp: Some(stamp),
        seen: seen_in(file, opened, now),
    }
}

fn seen_in(file: &DiskFile, opened: Result<(DiskFile, String), Box<CantOpen>>, now: &Rope) -> Seen {
    match opened {
        Ok((disk, text)) if disk.path == file.path => Seen::Text(Box::new(DiskText {
            edits: DiskEdits::between(&now.to_string(), &text),
            disk: disk.asked_like(file),
            text,
        })),
        Ok(_) => Seen::NothingNew,
        Err(cant_open) => match cant_open.reason {
            WhyNot::Binary | WhyNot::OtherEncoding | WhyNot::TooBig => Seen::CantEdit(cant_open),
            WhyNot::Folder
            | WhyNot::NotAFile
            | WhyNot::NotThere
            | WhyNot::PermissionDenied
            | WhyNot::BlockedByMacOs
            | WhyNot::Failed(_) => Seen::NothingNew,
        },
    }
}

fn stamp_of(path: &Path) -> io::Result<Stamp> {
    fs::symlink_metadata(path).map(|metadata| Stamp::of(&metadata))
}

fn is_gone(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(libc::ENOENT | libc::ENOTDIR))
}

impl Stamp {
    fn of(metadata: &Metadata) -> Stamp {
        Stamp {
            id: (metadata.dev(), metadata.ino()),
            size: metadata.len(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            changed: (metadata.ctime(), metadata.ctime_nsec()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;

    use tempfile::TempDir;

    use super::*;

    struct Sample {
        _root: TempDir,
        path: PathBuf,
        folders: SessionFolders,
        file: DiskFile,
        now: Rope,
    }

    impl Sample {
        fn new() -> Sample {
            let root = tempfile::tempdir().unwrap();
            let folder = root.path().canonicalize().unwrap();
            let path = folder.join("net.ts");
            fs::write(&path, "old\n").unwrap();
            let folders = SessionFolders::with(&[(&folder, true)]);
            let (file, text) = file_store::open(&path, &folders).unwrap();
            Sample {
                _root: root,
                path,
                folders,
                file,
                now: Rope::from(text.as_str()),
            }
        }

        fn look(&self, last: Option<Stamp>) -> Look {
            look(&self.file, last, &self.folders, &self.now)
        }
    }

    #[test]
    fn a_file_that_stays_is_read_once() {
        let sample = Sample::new();
        let first = sample.look(None);
        let Seen::Text(text) = first.seen else {
            panic!("the first look reads the file");
        };
        assert!(text.disk.has_the_text_of(&sample.file));
        assert_eq!(text.edits, DiskEdits::default());
        assert_eq!(sample.look(first.stamp).seen, Seen::NothingNew);
    }

    #[test]
    fn a_new_text_of_the_same_size_is_seen() {
        let sample = Sample::new();
        let first = sample.look(None);
        fs::write(&sample.path, "new\n").unwrap();
        let Seen::Text(text) = sample.look(first.stamp).seen else {
            panic!("the file changed");
        };
        assert_eq!(text.text, "new\n");
        assert_eq!(text.edits.lines_that_differ(), 1);
    }

    #[test]
    fn a_deleted_file_is_seen_and_so_is_the_one_that_takes_its_place() {
        let sample = Sample::new();
        let first = sample.look(None);
        fs::remove_file(&sample.path).unwrap();
        let gone = sample.look(first.stamp);
        assert_eq!((gone.stamp, gone.seen), (None, Seen::Deleted));
        fs::write(&sample.path, "other\n").unwrap();
        assert!(matches!(sample.look(None).seen, Seen::Text(_)));
    }

    #[test]
    fn a_link_that_takes_its_place_is_not_followed() {
        let sample = Sample::new();
        let first = sample.look(None);
        let secret = sample.path.with_file_name("secret");
        fs::write(&secret, "secret\n").unwrap();
        fs::remove_file(&sample.path).unwrap();
        symlink(&secret, &sample.path).unwrap();
        assert_eq!(sample.look(first.stamp).seen, Seen::NothingNew);
    }

    #[test]
    fn a_file_that_stops_being_text_says_so() {
        let sample = Sample::new();
        fs::write(&sample.path, [0, 1]).unwrap();
        assert!(matches!(sample.look(None).seen, Seen::CantEdit(_)));
    }
}
