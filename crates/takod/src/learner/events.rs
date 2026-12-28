use std::fs;
use std::io;
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use tako_protocol::learner::{Ability, Question};
use tako_protocol::task::{Confidence, TaskId};
use tako_protocol::types::SessionId;
use tako_redact::redact;
use time::OffsetDateTime;

use crate::{json_lines, timestamp};

pub const EVENTS_FILE: &str = "events.jsonl";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub at: String,
    #[serde(flatten)]
    pub what: What,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub concepts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<TaskId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum What {
    Answered(Answer),
    Gap {
        question: Question,
        ability: Ability,
        seconds: u32,
    },
    Skipped {
        question: Question,
        debt: String,
    },
    Cleared {
        debt: String,
    },
    Read,
    Wrote {
        lines: u32,
    },
    Shipped {
        lines: u32,
        by: ShippedBy,
    },
    YouKnow {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        undo: bool,
    },
    Changed,
    Moved {
        to: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub question: Question,
    pub ability: Ability,
    pub outcome: Outcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<Confidence>,
    pub seconds: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShippedBy {
    PullRequest,
    YourFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Right,
    Close,
    Wrong,
}

impl Event {
    pub fn now(what: What) -> Event {
        Event {
            at: timestamp::now_in_seconds(),
            what,
            files: Vec::new(),
            concepts: Vec::new(),
            session: None,
            task: None,
        }
    }

    pub fn about(self, files: Vec<String>) -> Event {
        Event { files, ..self }
    }

    pub fn in_task(self, session: &SessionId, task: Option<TaskId>) -> Event {
        Event {
            session: Some(session.clone()),
            task,
            ..self
        }
    }

    pub fn without_secrets(mut self, known_values: &[String]) -> Event {
        let names = self.files.iter_mut().chain(&mut self.concepts);
        let to = match &mut self.what {
            What::Moved { to } => Some(to),
            _ => None,
        };
        names
            .chain(to)
            .for_each(|name| *name = redact(name, known_values));
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Happened {
    pub at: OffsetDateTime,
    pub event: Event,
}

impl Happened {
    pub fn read(event: Event) -> Option<Happened> {
        let at = timestamp::parse(&event.at)?;
        Some(Happened { at, event })
    }

    pub fn answer(&self) -> Option<&Answer> {
        match &self.event.what {
            What::Answered(answer) => Some(answer),
            _ => None,
        }
    }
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

pub fn read(path: &Path) -> Vec<Happened> {
    let events = match json_lines::read_after::<Event>(path, 0) {
        Ok(added) => added.lines,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "can't read what you learned");
            Vec::new()
        }
    };
    let mut happened: Vec<Happened> = events.into_iter().filter_map(Happened::read).collect();
    happened.sort_by_key(|happened| happened.at);
    happened
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWERED: &str = r#"{"at":"2026-12-28T10:04:00Z","kind":"answered","question":"guess","ability":"reading","outcome":"right","confidence":"certain","seconds":21,"files":["src/sync/client.ts"],"concepts":["retries"],"session":"add-retry","task":"task-2"}"#;

    #[test]
    fn a_line_reads_back_as_it_was_written() {
        let event: Event = serde_json::from_str(ANSWERED).unwrap();
        assert_eq!(serde_json::to_string(&event).unwrap(), ANSWERED);
    }

    #[test]
    fn a_line_nobody_can_read_leaves_the_others() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(EVENTS_FILE);
        let read_later = r#"{"at":"2026-12-28T11:00:00Z","kind":"read","files":["a.ts"]}"#;
        let no_time = r#"{"at":"yesterday","kind":"read","files":["a.ts"]}"#;
        let text = format!("{read_later}\n{{\"kind\":\"danced\"}}\n{no_time}\n{ANSWERED}\n");
        fs::write(&path, text).unwrap();
        let kinds: Vec<_> = read(&path).into_iter().map(|own| own.event.what).collect();
        assert!(
            matches!(kinds.as_slice(), [What::Answered(_), What::Read]),
            "{kinds:?}"
        );
    }

    #[test]
    fn a_secret_in_a_path_stays_out() {
        let known = ["hunter2hunter2".to_string()];
        let moved = Event::now(What::Moved {
            to: "new/hunter2hunter2.ts".to_string(),
        });
        let event = moved.about(vec!["old/hunter2hunter2.ts".to_string()]);
        let text = serde_json::to_string(&event.without_secrets(&known)).unwrap();
        assert!(!text.contains("hunter2"), "{text}");
    }
}
