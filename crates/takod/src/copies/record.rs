use std::ffi::OsStr;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Record {
    bytes: Vec<u8>,
}

impl Record {
    pub fn add(&mut self, kind: u8, value: &[u8]) {
        self.bytes.push(kind);
        self.bytes.extend_from_slice(value);
        self.bytes.push(0);
    }

    pub fn add_path(&mut self, kind: u8, path: &Path) {
        self.add(kind, path.as_os_str().as_bytes());
    }

    pub fn write(&self, place: &Path) -> io::Result<()> {
        let parent = place.parent().unwrap_or(place);
        let mut written = tempfile::NamedTempFile::new_in(parent)?;
        written.write_all(&self.bytes)?;
        written.persist(place)?;
        Ok(())
    }
}

pub fn lines(bytes: &[u8]) -> Option<impl Iterator<Item = (u8, &[u8])>> {
    let lines = bytes.strip_suffix(&[0])?.split(|byte| *byte == 0);
    let lines: Option<Vec<_>> = lines
        .map(|line| line.split_first().map(|(kind, value)| (*kind, value)))
        .collect();
    lines.map(Vec::into_iter)
}

pub fn text(value: &[u8]) -> Option<&str> {
    std::str::from_utf8(value).ok()
}

pub fn path(value: &[u8]) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(value))
}
