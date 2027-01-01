use std::sync::Arc;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use tako_protocol::RpcError;
use tako_protocol::learning_session::{
    ClearedSkip, DueItem, Ended, Learn, LearningSession, MINUTES, Topic, WhySuggested,
};
use tako_protocol::storage::RepoId;
use tako_protocol::trace::MapFile;
use tako_protocol::types::SessionId;

use super::close;
use super::explains::{self, Idea};
use super::form;
use super::pretest::{self, Pretest};
use super::time::Time;
use super::trace::{self, Trace};
use super::your_part::{self, YourPart};
use super::{DUE, MOST_CONCEPTS, MOST_FILES, is_in};
use crate::daemon::Daemon;
use crate::learner;
use crate::learner::events::{Event, What};
use crate::loops::record::TaskRun;
use crate::loops::run::RunState;

const NO_TOPIC: &str = "Name what you want to learn.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningRun {
    pub topic: Topic,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<WhySuggested>,
    pub minutes: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pretest: Option<Pretest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<Trace>,
    #[serde(default)]
    pub level: u8,
    #[serde(default)]
    pub your_part: YourPart,
    #[serde(default)]
    pub idea: Idea,
    #[serde(default)]
    pub time: Time,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cleared: Vec<ClearedSkip>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looks_for_items: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Vec<DueItem>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_closing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still_unclear: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level_after: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_item_comes_back: Option<String>,
}

impl LearningRun {
    pub fn of_the_pick(learn: Learn) -> LearningRun {
        LearningRun {
            topic: learn.topic,
            why: learn.why,
            minutes: learn.minutes,
            pretest: None,
            trace: None,
            level: 0,
            your_part: YourPart::default(),
            idea: Idea::default(),
            time: Time::default(),
            cleared: Vec::new(),
            looks_for_items: false,
            due: None,
            is_closing: false,
            still_unclear: None,
            level_after: None,
            first_item_comes_back: None,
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
        if let Some(trace) = &mut self.trace {
            texts.extend(trace.map.texts());
            texts.extend(trace.about_the_guess.as_mut().map(|about| &mut about.text));
        }
        texts.extend(&mut self.your_part.writers_version);
        texts.extend(&mut self.idea.question);
        texts.extend(&mut self.still_unclear);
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
        pretest_score: pretest::score(run),
        has_no_path: trace::has_no_path(run),
        trace: trace::shown(run),
        form: form::of(run),
        has_no_part_for_you: your_part::says_there_is_none(run),
        time: own.time.shown(),
        cleared: own.cleared.clone(),
        due: own.due.clone().filter(|_| is_in(run, DUE)),
        ended: own.level_after.map(|level_now| Ended {
            level_before: own.level,
            level_now,
            items_made: run.learning.items_made,
            first_comes_back: own.first_item_comes_back.clone(),
        }),
    })
}

pub fn ends_when_it_is_time(daemon: &Daemon, session: &SessionId) {
    let run = daemon.runs().get(session);
    let ends = |run: &TaskRun| {
        let own = run.learns.as_ref();
        run.run.state == RunState::Done && own.is_some_and(|own| own.level_after.is_none())
    };
    let Some(run) = run.filter(ends) else {
        return;
    };
    let level = run
        .learns
        .as_ref()
        .map(|own| trace::whole_topic(own.trace.as_ref(), &own.topic))
        .map(|topic| daemon.learner().level_of(&topic));
    explains::gives_back_the_earlier_question(daemon, session);
    if run.learns.as_ref().is_some_and(|own| !own.is_closing) {
        close::is_clear_now(daemon, &run);
    }
    daemon.change_run(session, |run| {
        if let Some(own) = &mut run.learns {
            own.level_after = level;
        }
    });
}

pub fn an_item_comes_back(daemon: &Daemon, session: &SessionId, due: Date) {
    daemon.change_run(session, |run| {
        if let Some(own) = &mut run.learns {
            let due = due.to_string();
            let earlier = own.first_item_comes_back.take().filter(|own| *own <= due);
            own.first_item_comes_back = Some(earlier.unwrap_or(due));
        }
    });
}

pub fn record(daemon: &Arc<Daemon>, run: &TaskRun, what: What) {
    let Some(own) = &run.learns else {
        return;
    };
    let topic = &own.topic;
    let event = Event {
        concepts: topic.concepts.clone(),
        ..Event::now(what).about(topic.files.clone())
    };
    save(daemon, run, topic.repo.as_ref(), event);
}

pub fn record_about(daemon: &Arc<Daemon>, run: &TaskRun, file: &MapFile, what: What) {
    let event = Event::now(what).about(vec![file.path.clone()]);
    save(daemon, run, Some(&file.repo), event);
}

fn save(daemon: &Arc<Daemon>, run: &TaskRun, repo: Option<&RepoId>, event: Event) {
    let event = event.in_task(&run.session, Some(run.task.clone()));
    if let Err(error) = learner::record(daemon, repo, event) {
        tracing::warn!(%error, "can't save an answer of a learning session");
    }
}
