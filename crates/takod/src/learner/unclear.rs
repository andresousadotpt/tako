use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tako_protocol::note::NoteId;
use tako_protocol::storage::RepoId;

use super::{LEARNER_FOLDER, Learner, locked};
use crate::atomic;

const UNCLEAR_FILE: &str = "unclear.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unclear {
    pub note: NoteId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<RepoId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub concepts: Vec<String>,
    pub at: String,
}

impl Learner {
    pub fn still_unclear(&self) -> Vec<Unclear> {
        let file = file_in(&self.home);
        read(&file)
            .inspect_err(|error| tracing::warn!(%error, "can't read what was still unclear"))
            .unwrap_or_default()
    }

    pub fn is_clear_now(&self, note: &NoteId) -> io::Result<()> {
        let _one_at_a_time = locked(&self.writing);
        let mut lines = self.still_unclear();
        let before = lines.len();
        lines.retain(|line| line.note != *note);
        if lines.len() == before {
            return Ok(());
        }
        let mut text = serde_json::to_string_pretty(&lines)?;
        text.push('\n');
        atomic::replace_file(&file_in(&self.home), text.as_bytes())
    }
}

fn file_in(home: &Path) -> PathBuf {
    home.join(LEARNER_FOLDER).join(UNCLEAR_FILE)
}

fn read(file: &Path) -> io::Result<Vec<Unclear>> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(serde_json::from_str(&text)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO: &str = r#"[
        { "note": "why-it-retries", "repo": "github.com/acme/api", "files": ["a.ts"], "at": "2026-12-29T10:04:00Z" },
        { "note": "what-a-token-is", "concepts": ["OAuth"], "at": "2026-12-28T10:04:00Z" }
    ]"#;

    fn learner(text: &str) -> (tempfile::TempDir, Learner) {
        let home = tempfile::tempdir().unwrap();
        let file = file_in(home.path());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
        let learner = Learner::new(home.path());
        (home, learner)
    }

    #[test]
    fn a_line_goes_away_alone() {
        let (_home, learner) = learner(TWO);
        let gone = NoteId("why-it-retries".to_string());
        learner.is_clear_now(&gone).unwrap();
        learner.is_clear_now(&gone).unwrap();
        let left = learner.still_unclear();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].note.0, "what-a-token-is");
        assert_eq!(left[0].concepts, ["OAuth"]);
    }

    #[test]
    fn a_file_that_cant_be_read_has_no_lines() {
        let (home, learner) = learner("not json");
        assert!(learner.still_unclear().is_empty());
        fs::remove_file(file_in(home.path())).unwrap();
        assert!(learner.still_unclear().is_empty());
    }
}
