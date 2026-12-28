use serde::{Deserialize, Serialize};

use crate::storage::RepoId;
use crate::task::Author;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub by: Author,
    pub repo: RepoId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idea: Option<Idea>,
    pub verdict: EvidenceVerdict,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Idea {
    pub number: usize,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub yours: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceVerdict {
    Supports,
    Against,
    Cause,
}

impl Evidence {
    pub fn is_the_cause(&self) -> bool {
        self.verdict == EvidenceVerdict::Cause
    }

    pub fn lines(&self) -> impl Iterator<Item = (&str, u32)> {
        self.source.split_whitespace().filter_map(file_and_line)
    }
}

pub fn file_and_line(word: &str) -> Option<(&str, u32)> {
    let (path, line) = word.trim_end_matches(',').rsplit_once(':')?;
    let line = line.parse().ok().filter(|line| *line > 0)?;
    (!path.is_empty()).then_some((path, line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arm::ArmId;

    fn lines(source: &str) -> Vec<(String, u32)> {
        let evidence = Evidence {
            by: Author {
                name: "Tester".to_string(),
                arm: ArmId("tester-1".to_string()),
            },
            repo: RepoId("github.com/example/api".to_string()),
            idea: None,
            verdict: EvidenceVerdict::Cause,
            text: "No two keys match.".to_string(),
            code: None,
            source: source.to_string(),
        };
        let lines = evidence.lines();
        lines.map(|(path, line)| (path.to_string(), line)).collect()
    }

    #[test]
    fn a_source_names_files_with_their_line() {
        let both = lines("sync/time.ts:40, sync/client.ts:88 and the log");
        let names = [("sync/time.ts", 40), ("sync/client.ts", 88)];
        assert_eq!(both, names.map(|(path, line)| (path.to_string(), line)));
        assert_eq!(lines("cargo test cache"), []);
        assert_eq!(lines("cache/key.ts:0 key.ts:x :4"), []);
    }
}
