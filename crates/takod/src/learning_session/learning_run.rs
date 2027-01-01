use serde::{Deserialize, Serialize};
use tako_protocol::RpcError;
use tako_protocol::learning_session::{Learn, LearningSession, MINUTES, Topic, WhySuggested};
use tako_protocol::storage::RepoId;

use super::pretest::{self, Pretest};
use super::{MOST_CONCEPTS, MOST_FILES};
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
}

impl LearningRun {
    pub fn of_the_pick(learn: Learn) -> LearningRun {
        LearningRun {
            topic: learn.topic,
            why: learn.why,
            minutes: learn.minutes,
            pretest: None,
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
        LearningRun {
            topic: Topic {
                name: name.to_string(),
                repo,
                files,
                concepts: Vec::new(),
            },
            why: None,
            minutes: MINUTES[0],
            pretest: None,
        }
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
        guess_comes_first: pretest::comes_first(run),
        pretest: pretest::shown(run),
    })
}
