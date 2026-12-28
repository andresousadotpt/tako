use std::path::Path;

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::learner::Ability;
use tako_protocol::storage::FileError;
use tako_protocol::task::TaskId;
use tako_protocol::types::SessionId;

use super::fixed_error::FixedError;
use super::source_lines::SourceLines;
use crate::yaml::{self, Frontmatter, file_error};

const ANSWER: &str = "## Answer";
const NO_HEAD: &str = "A practice item starts with its fields, between two --- lines.";
const NO_ANSWER: &str = "A practice item needs an answer, under ## Answer.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub head: Head,
    pub question: String,
    pub answer: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    pub format: Format,
    pub ability: Ability,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<ItemState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub concepts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub in_order: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub source: Source,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_this: Vec<ReadThis>,
    pub made: Made,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Flashcard,
    Explain,
    Trace,
    OrderLines,
    MultipleChoice,
    Coding,
    BreakIt,
    Drill,
}

impl Format {
    pub fn needs_a_command(self) -> bool {
        matches!(self, Format::Trace | Format::BreakIt | Format::Coding)
    }

    pub fn answer_is_in_the_output(self) -> bool {
        matches!(self, Format::Trace | Format::BreakIt)
    }

    pub fn has_choices(self) -> bool {
        matches!(
            self,
            Format::Trace | Format::BreakIt | Format::MultipleChoice
        )
    }

    pub fn shows_code(self) -> bool {
        matches!(self, Format::Trace | Format::BreakIt | Format::Coding)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Changed,
    Flagged,
    Later,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Source {
    Code(SourceLines),
    Test {
        test: SourceLines,
        passed_with: String,
    },
    Doc {
        doc: String,
        tier: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        version: Option<String>,
    },
    Error(FixedError),
}

impl Source {
    pub fn lines_mut(&mut self) -> Option<&mut SourceLines> {
        match self {
            Source::Code(lines) | Source::Test { test: lines, .. } => Some(lines),
            Source::Doc { .. } | Source::Error(_) => None,
        }
    }

    pub fn lines(&self) -> Option<&SourceLines> {
        match self {
            Source::Code(lines) | Source::Test { test: lines, .. } => Some(lines),
            Source::Doc { .. } | Source::Error(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadThis {
    pub url: String,
    pub look_for: String,
    pub minutes: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    pub at: String,
    pub by: String,
    pub from: MadeFrom,
    pub session: SessionId,
    pub task: TaskId,
    pub arm: ArmId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MadeFrom {
    Surprise,
    LuckyGuess,
    Missed,
    New,
    YourNote,
    FixedError,
}

impl Item {
    pub fn read(path: &Path, text: &str) -> Result<Item, FileError> {
        let Frontmatter { yaml, body } =
            yaml::split_frontmatter(text).map_err(|error| file_error(path, error.to_string()))?;
        let head = yaml.ok_or_else(|| file_error(path, NO_HEAD))?;
        let (question, answer) = body
            .split_once(&format!("\n{ANSWER}\n"))
            .ok_or_else(|| file_error(path, NO_ANSWER))?;
        Ok(Item {
            head: yaml::parse(path, head)?,
            question: question.trim().to_string(),
            answer: answer.trim().to_string(),
        })
    }

    pub fn text(&self) -> Result<String, String> {
        let head = serde_saphyr::to_string(&self.head).map_err(|error| error.to_string())?;
        let Item {
            question, answer, ..
        } = self;
        Ok(format!(
            "---\n{head}---\n\n{question}\n\n{ANSWER}\n\n{answer}\n"
        ))
    }

    pub fn is_active(&self) -> bool {
        self.head.state.is_none()
    }
}

#[cfg(test)]
pub mod samples {
    use super::*;

    pub fn made() -> Made {
        Made {
            at: "2026-12-28T10:00:00Z".to_string(),
            by: "scribe".to_string(),
            from: MadeFrom::Surprise,
            session: SessionId("add-retry".to_string()),
            task: TaskId("task-2".to_string()),
            arm: ArmId("scribe-1".to_string()),
        }
    }

    pub fn why_a_key(source: Source) -> Item {
        let choices = [
            "It's faster",
            "The server saves a write once",
            "The API needs it",
        ];
        Item {
            head: Head {
                format: Format::MultipleChoice,
                ability: Ability::Understanding,
                state: None,
                concepts: vec!["idempotency".to_string()],
                choices: choices.map(str::to_string).to_vec(),
                right: Some(2),
                in_order: Vec::new(),
                code: None,
                command: None,
                source,
                read_this: Vec::new(),
                made: made(),
            },
            question: "Why does the retry send a key with each batch?".to_string(),
            answer: "A retry can send the same write twice.".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::source_lines::Lines;
    use super::*;

    fn read(text: &str) -> Result<Item, FileError> {
        Item::read(Path::new("item.md"), text)
    }

    fn lines() -> SourceLines {
        SourceLines::new(
            "src/sync/client.ts",
            Lines { from: 41, to: 45 },
            "send(key)",
        )
    }

    #[test]
    fn an_item_reads_back_as_it_was_written() {
        let sources = [
            Source::Code(lines()),
            Source::Test {
                test: lines(),
                passed_with: "npm test".to_string(),
            },
            Source::Doc {
                doc: "https://example.com/spec".to_string(),
                tier: 1,
                version: Some("2.1".to_string()),
            },
            Source::Error(FixedError {
                error: "expected 200\ngot: Promise".to_string(),
                fix: "client.ts\n-send()\n+await send()".to_string(),
                passed_with: "npm test".to_string(),
            }),
        ];
        for source in sources {
            let item = samples::why_a_key(source);
            let text = item.text().unwrap();
            assert_eq!(read(&text).unwrap(), item, "{text}");
        }
    }

    #[test]
    fn you_can_read_the_file_too() {
        let text = samples::why_a_key(Source::Code(lines())).text().unwrap();
        assert!(text.starts_with("---\nformat: multiple_choice\n"), "{text}");
        assert!(text.contains("lines: 41-45\n"), "{text}");
        assert!(
            text.ends_with("batch?\n\n## Answer\n\nA retry can send the same write twice.\n"),
            "{text}"
        );
    }

    #[test]
    fn a_broken_file_says_why() {
        let error = |text: &str| read(text).unwrap_err().message;
        assert_eq!(error("Why?\n\n## Answer\n\nSo.\n"), NO_HEAD);
        assert_eq!(error("---\nformat: flashcard\n---\n\nWhy?\n"), NO_ANSWER);
        assert!(!error("---\nformat: poem\n---\n\nWhy?\n\n## Answer\n\nSo.\n").is_empty());
    }
}
