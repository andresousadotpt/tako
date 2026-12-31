use tako_protocol::learner::{Ability, HowSkipped, Question};
use tako_protocol::task::{Confidence, TaskId};
use tako_protocol::types::SessionId;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use super::events::{Answer, Event, Happened, Outcome, What};

pub const FILE: &str = "src/sync/client.ts";

#[derive(Clone)]
pub struct Story {
    pub now: OffsetDateTime,
    pub events: Vec<Happened>,
    session: u32,
    made_at: String,
    task: Option<u32>,
    files: Vec<String>,
}

impl Story {
    pub fn starts(now: OffsetDateTime) -> Story {
        Story {
            now,
            events: Vec::new(),
            session: 1,
            made_at: "2026-01-05T08:00:00Z".to_string(),
            task: Some(1),
            files: vec![FILE.to_string()],
        }
    }

    pub fn in_files(self, files: &[&str]) -> Story {
        let files = files.iter().map(ToString::to_string).collect();
        Story { files, ..self }
    }

    pub fn with_no_task(self) -> Story {
        Story { task: None, ..self }
    }

    pub fn next_task(mut self) -> Story {
        self.task = self.task.map(|task| task + 1);
        self.now += Duration::hours(1);
        self
    }

    pub fn next_session(mut self) -> Story {
        self.session += 1;
        self.next_task()
    }

    pub fn made_again(mut self) -> Story {
        self.made_at = self.now.format(&Rfc3339).unwrap();
        self.now += Duration::hours(1);
        self
    }

    pub fn after_days(mut self, days: i64) -> Story {
        self.now += Duration::days(days);
        self
    }

    pub fn then(mut self, what: What) -> Story {
        let event = Event {
            at: self.now.format(&Rfc3339).unwrap(),
            session: self
                .task
                .map(|_| SessionId(format!("api-{}", self.session))),
            session_made_at: self.task.map(|_| self.made_at.clone()),
            task: self.task.map(|task| TaskId(format!("task-{task}"))),
            ..Event::now(what).about(self.files.clone())
        };
        self.events.push(Happened::read(event).unwrap());
        self
    }

    pub fn gap(self) -> Story {
        self.then(What::Gap {
            question: Question::Guess,
            ability: Ability::Reading,
            seconds: 30,
        })
    }

    pub fn skip(self, debt: &str) -> Story {
        self.then(What::Skipped {
            question: Question::Guess,
            debt: Some(debt.to_string()),
            how: Some(HowSkipped::Skipped),
            seconds: None,
        })
    }
}

pub fn sure(outcome: Outcome) -> What {
    answer(outcome, Confidence::Certain)
}

pub fn answer(outcome: Outcome, confidence: Confidence) -> What {
    What::Answered(Answer {
        question: Question::Guess,
        ability: Ability::Reading,
        outcome,
        confidence: Some(confidence),
        seconds: 12,
    })
}
