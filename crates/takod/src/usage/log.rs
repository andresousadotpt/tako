use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::types::SessionId;

use crate::json_lines::{self, Added};

const EXTENSION: &str = "jsonl";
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

impl UsageLog {
    pub fn new(folder: PathBuf) -> UsageLog {
        UsageLog { folder }
    }

    pub fn append(&self, line: &Line) -> io::Result<()> {
        let month = line.at.get(MONTH).ok_or(io::ErrorKind::InvalidInput)?;
        let path = self.folder.join(month).with_extension(EXTENSION);
        json_lines::append(&path, line)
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

pub fn read_after(path: &Path, start: u64) -> io::Result<Added<Line>> {
    json_lines::read_after(path, start)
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

    fn tokens(added: &Added<Line>) -> Vec<Option<u64>> {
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
}
