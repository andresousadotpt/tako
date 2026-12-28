use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::types::SessionId;

const EXTENSION: &str = "jsonl";
const FILE_MODE: u32 = 0o600;
const MONTH: std::ops::Range<usize> = 0..7;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub at: String,
    pub session: SessionId,
    pub arm: ArmId,
    pub agent: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub bot: Option<String>,
    pub tokens: Option<u64>,
    pub used: Option<u64>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct UsageLog {
    folder: PathBuf,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub lines: Vec<Line>,
    pub read_to: u64,
}

impl UsageLog {
    pub fn new(folder: PathBuf) -> UsageLog {
        UsageLog { folder }
    }

    pub fn append(&self, line: &Line) -> io::Result<()> {
        let month = line.at.get(MONTH).ok_or(io::ErrorKind::InvalidInput)?;
        let path = self.folder.join(month).with_extension(EXTENSION);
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

    pub fn files(&self) -> io::Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.folder)? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|extension| extension == EXTENSION)
            {
                files.push(path);
            }
        }
        files.sort();
        Ok(files)
    }
}

pub fn read_after(path: &Path, start: u64) -> io::Result<Added> {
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
                    tracing::warn!(path = %path.display(), %error, "can't read a line of the usage log");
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

    fn line(at: &str, tokens: u64) -> Line {
        Line {
            at: at.to_string(),
            session: SessionId("api-2".to_string()),
            arm: ArmId("claude-code-1".to_string()),
            agent: "claude-code".to_string(),
            model: Some("sonnet".to_string()),
            effort: None,
            bot: None,
            tokens: Some(tokens),
            used: Some(84_210),
            size: Some(200_000),
        }
    }

    fn tokens(added: &Added) -> Vec<Option<u64>> {
        added.lines.iter().map(|line| line.tokens).collect()
    }

    #[test]
    fn each_month_has_its_own_file_with_one_line_per_turn() {
        let temp = tempfile::tempdir().unwrap();
        let log = UsageLog::new(temp.path().to_path_buf());
        log.append(&line("2026-11-30T23:59:59Z", 1)).unwrap();
        log.append(&line("2026-12-01T00:00:01Z", 2)).unwrap();
        log.append(&line("2026-12-01T00:00:02Z", 3)).unwrap();
        fs::write(temp.path().join("notes.txt"), "not a log").unwrap();
        let files = log.files().unwrap();
        assert_eq!(
            files,
            [
                temp.path().join("2026-11.jsonl"),
                temp.path().join("2026-12.jsonl")
            ]
        );
        assert_eq!(
            tokens(&read_after(&files[1], 0).unwrap()),
            [Some(2), Some(3)]
        );
    }

    #[test]
    fn reading_goes_on_where_it_stopped() {
        let temp = tempfile::tempdir().unwrap();
        let log = UsageLog::new(temp.path().to_path_buf());
        log.append(&line("2026-12-01T00:00:01Z", 1)).unwrap();
        let path = log.files().unwrap().remove(0);
        let first = read_after(&path, 0).unwrap();
        log.append(&line("2026-12-01T00:00:02Z", 2)).unwrap();
        assert_eq!(
            tokens(&read_after(&path, first.read_to).unwrap()),
            [Some(2)]
        );
    }

    #[test]
    fn a_line_cut_off_by_a_crash_loses_only_itself() {
        let temp = tempfile::tempdir().unwrap();
        let log = UsageLog::new(temp.path().to_path_buf());
        let path = temp.path().join("2026-12.jsonl");
        fs::write(&path, "{\"at\": \"2026-12").unwrap();
        assert_eq!(read_after(&path, 0).unwrap(), Added::default());
        log.append(&line("2026-12-01T00:00:02Z", 2)).unwrap();
        assert_eq!(tokens(&read_after(&path, 0).unwrap()), [Some(2)]);
    }
}
