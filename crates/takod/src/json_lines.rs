use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::SystemTime;

use serde::Serialize;
use serde::de::DeserializeOwned;

const FILE_MODE: u32 = 0o600;

#[derive(Debug, PartialEq, Eq)]
pub struct Added<Line> {
    pub lines: Vec<Line>,
    pub read_to: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    length: u64,
    modified: SystemTime,
}

pub fn stamp_of(path: &Path) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok()?;
    Some(Stamp {
        length: metadata.len(),
        modified: metadata.modified().ok()?,
    })
}

pub fn append(path: &Path, line: &impl Serialize) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .mode(FILE_MODE)
        .open(path)?;
    let mut text = String::new();
    if ends_inside_a_line(&mut file)? {
        text.push('\n');
    }
    text.push_str(&serde_json::to_string(line)?);
    text.push('\n');
    file.write_all(text.as_bytes())
}

pub fn read_after<Line: DeserializeOwned>(path: &Path, start: u64) -> io::Result<Added<Line>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let whole_lines = bytes
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |last| last + 1);
    let lines = bytes[..whole_lines]
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            serde_json::from_slice(line)
                .inspect_err(|error| {
                    tracing::warn!(path = %path.display(), %error, "can't read a line");
                })
                .ok()
        })
        .collect();
    Ok(Added {
        lines,
        read_to: start + whole_lines as u64,
    })
}

fn ends_inside_a_line(file: &mut File) -> io::Result<bool> {
    if file.metadata()?.len() == 0 {
        return Ok(false);
    }
    let mut last = [0];
    file.seek(SeekFrom::End(-1))?;
    file.read_exact(&mut last)?;
    Ok(last != *b"\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(path: &Path, start: u64) -> Vec<u32> {
        read_after(path, start).unwrap().lines
    }

    #[test]
    fn reading_goes_on_where_it_stopped() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("numbers.jsonl");
        append(&path, &1).unwrap();
        let first = read_after::<u32>(&path, 0).unwrap();
        append(&path, &2).unwrap();
        assert_eq!(numbers(&path, first.read_to), [2]);
    }

    #[test]
    fn a_line_cut_off_by_a_crash_loses_only_itself() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("numbers.jsonl");
        fs::write(&path, "1\n{\"at\": \"2026-12").unwrap();
        assert_eq!(numbers(&path, 0), [1]);
        append(&path, &2).unwrap();
        assert_eq!(numbers(&path, 0), [1, 2]);
    }
}
