use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tako_protocol::RpcError;
use tako_protocol::learning_session::{Learn, LearningSession, MINUTES, Topic, WhySuggested};
use tako_protocol::storage::RepoId;

use super::form;
use super::pretest::{self, Pretest};
use super::your_part::{self, YourPart};
use super::{MOST_CONCEPTS, MOST_FILES};
use crate::daemon::Daemon;
use crate::learner;
use crate::learner::events::{Event, What};
use crate::loops::record::TaskRun;

const NO_TOPIC: &str = "Name what you want to learn.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningRun {
    pub topic: Topic,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<WhySuggested>,
    pub minutes: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pretest: Option<Pretest>,
    #[serde(default)]
    pub level: u8,
    #[serde(default)]
    pub your_part: YourPart,
}

impl LearningRun {
    pub fn of_the_pick(learn: Learn) -> LearningRun {
        LearningRun {
            topic: learn.topic,
            why: learn.why,
            minutes: learn.minutes,
            pretest: None,
            level: 0,
            your_part: YourPart::default(),
        }
    }

    pub fn picked_again(&self) -> Learn {
        Learn {
            topic: self.topic.clone(),
            why: self.why.clone(),
            minutes: self.minutes,
        }
    }

    pub fn about(name: &str, named: Option<(RepoId, Vec<String>)>) -> LearningRun {
        let (repo, files) = named.unzip();
        let mut files = files.unwrap_or_default();
        files.truncate(MOST_FILES);
        let topic = Topic {
            name: name.to_string(),
            repo,
            files,
            concepts: Vec::new(),
        };
        LearningRun::of_the_pick(Learn {
            topic,
            why: None,
            minutes: MINUTES[0],
        })
    }

    pub fn at_level(self, level: u8) -> LearningRun {
        LearningRun { level, ..self }
    }

    pub fn texts(&mut self) -> Vec<&mut String> {
        let Topic {
            name,
            files,
            concepts,
            ..
        } = &mut self.topic;
        let mut texts = vec![name];
        texts.extend(files.iter_mut().chain(concepts));
        texts.extend(self.pretest.iter_mut().flat_map(Pretest::texts));
        texts.extend(&mut self.your_part.writers_version);
        texts
    }
}

pub fn checked(mut learn: Learn) -> Result<Learn, RpcError> {
    let Topic {
        name,
        files,
        concepts,
        ..
    } = &mut learn.topic;
    *name = name.trim().to_string();
    if name.is_empty() {
        return Err(RpcError::invalid_request(NO_TOPIC));
    }
    files.truncate(MOST_FILES);
    concepts.truncate(MOST_CONCEPTS);
    if !MINUTES.contains(&learn.minutes) {
        let [short, long] = MINUTES;
        let message = format!("A learning session takes {short} or {long} minutes.");
        return Err(RpcError::invalid_request(message));
    }
    Ok(learn)
}

pub fn shown(run: &TaskRun) -> Option<LearningSession> {
    let own = run.learns.as_ref()?;
    Some(LearningSession {
        topic: own.topic.clone(),
        minutes: own.minutes,
        hidden_arms: your_part::hidden_arms(run),
        pretest: pretest::shown(run),
        form: form::of(run),
        has_no_part_for_you: your_part::says_there_is_none(run),
    })
}

pub fn record(daemon: &Arc<Daemon>, run: &TaskRun, what: What) {
    let Some(own) = &run.learns else {
        return;
    };
    let topic = &own.topic;
    let event = Event {
        concepts: topic.concepts.clone(),
        ..Event::now(what)
    };
    let event = event
        .about(topic.files.clone())
        .in_task(&run.session, Some(run.task.clone()));
    if let Err(error) = learner::record(daemon, topic.repo.as_ref(), event) {
        tracing::warn!(%error, "can't save an answer of a learning session");
    }
}
