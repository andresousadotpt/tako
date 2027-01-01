use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tako_protocol::explain::{ExplainBack, ExplainState};
use tako_protocol::learner::{Ability, HowSkipped, Question};
use tako_protocol::learning_session::WhySuggested;
use tako_protocol::types::SessionId;

use super::learning_run::{LearningRun, record};
use super::{EXPLAIN, goes_on, is_in, prompt};
use crate::daemon::Daemon;
use crate::learner::clear::{Explained, clear};
use crate::learner::debt::RepoFile;
use crate::learner::events::{Answer, Outcome, What};
use crate::learning::{self, CoachPart};
use crate::loops::record::TaskRun;
use crate::tasks;

const IN_YOUR_OWN_WORDS: &str = "Explain the idea in one or two sentences.";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Idea {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_coming: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earlier: Option<ExplainBack>,
}

pub fn asks_with_the_check(daemon: &Daemon, run: &TaskRun) -> bool {
    let asks = daemon.change_run(&run.session, |run| {
        let has_no_question = run.learns.as_ref()?.idea.question.is_none();
        let coach = run.learning.coach.as_mut().filter(|_| has_no_question)?;
        coach.part = CoachPart::AsksWhy;
        Some(())
    });
    asks.flatten().is_some()
}

pub fn asks_with_the_verdict(daemon: &Daemon, run: &TaskRun) -> bool {
    let newest = daemon.runs().get(&run.session);
    newest.is_some_and(|newest| is_still_to_come(&newest) && asks_with_the_check(daemon, &newest))
}

pub fn asks_when_it_is_time(daemon: &Arc<Daemon>, session: &SessionId) {
    let starts = daemon.change_run(session, |run| {
        let is_here = is_in(run, EXPLAIN);
        let own = &mut run.learns.as_mut().filter(|_| is_here)?.idea;
        let is_new = !own.is_open && !own.is_coming;
        own.is_coming |= is_new;
        is_new.then(|| run.clone())
    });
    let Some(run) = starts.flatten() else {
        return;
    };
    if run
        .learns
        .as_ref()
        .is_some_and(|own| own.idea.question.is_some())
    {
        opens(daemon, &run);
    } else {
        tokio::spawn(coach_asks(Arc::clone(daemon), run));
    }
}

async fn coach_asks(daemon: Arc<Daemon>, asked_in: TaskRun) {
    learning::until_your_guess_is_judged(&daemon, &asked_in.session).await;
    let run = daemon.runs().get(&asked_in.session);
    let still_asks = |run: &TaskRun| run.task == asked_in.task && is_still_to_come(run);
    let Some(run) = run.filter(still_asks) else {
        return;
    };
    let Some(own) = &run.learns else {
        return;
    };
    let asks_already = run
        .learning
        .coach
        .as_ref()
        .is_some_and(|coach| coach.part == CoachPart::AsksWhy);
    let text = |_: &[String]| prompt::ask_the_idea(own);
    let asks = async {
        if asks_already {
            return;
        }
        let part = CoachPart::AsksWhy;
        let told = learning::tell_the_coach(&daemon, &run, part, Ability::Understanding, text);
        if let Err(error) = told.await {
            tracing::warn!(error = error.message, "the Coach can't ask about the idea");
            isnt_asked(&daemon, &run);
        }
    };
    let is_late = async {
        tokio::time::sleep(daemon.config().coach.for_a_question).await;
        isnt_asked(&daemon, &run);
    };
    tokio::join!(asks, is_late);
}

pub fn is_asked(daemon: &Daemon, run: &TaskRun, question: String) {
    daemon.change_run(&run.session, |newest| {
        let is_the_same = newest.task == run.task;
        if let Some(own) = newest.learns.as_mut().filter(|_| is_the_same) {
            own.idea.question.get_or_insert(question);
        }
    });
    opens(daemon, run);
}

pub fn isnt_asked(daemon: &Daemon, run: &TaskRun) {
    learning::the_coach_rests(daemon, &run.session, CoachPart::AsksWhy);
    let newest = daemon.runs().get(&run.session);
    if newest.is_some_and(|newest| newest.task == run.task && is_still_to_come(&newest)) {
        is_asked(daemon, run, IN_YOUR_OWN_WORDS.to_string());
    }
}

pub fn is_still_to_come(run: &TaskRun) -> bool {
    let own = run.learns.as_ref();
    is_in(run, EXPLAIN) && own.is_some_and(|own| !own.idea.is_open)
}

fn opens(daemon: &Daemon, run: &TaskRun) {
    let question = daemon.change_run(&run.session, |newest| {
        if newest.task != run.task || !is_still_to_come(newest) {
            return None;
        }
        let own = newest.learns.as_mut()?;
        let question = own.idea.question.clone()?;
        own.idea.is_open = true;
        Some(question)
    });
    let Some(question) = question.flatten() else {
        return;
    };
    let new = ExplainBack {
        question,
        about: None,
        reasons: Vec::new(),
        state: ExplainState::Open,
        seconds: 0,
    };
    let earlier = tasks::change_explain(daemon, &run.session, &run.task, |explain| {
        Ok(explain.replace(new).filter(|earlier| !earlier.is_over()))
    });
    daemon.change_run(&run.session, |run| {
        if let (Some(own), Ok(earlier)) = (&mut run.learns, earlier) {
            own.idea.earlier = earlier;
        }
    });
}

pub fn gives_back_the_earlier_question(daemon: &Daemon, session: &SessionId) {
    let of_the_session = daemon.change_run(session, |run| {
        let idea = &mut run.learns.as_mut()?.idea;
        let is_open = idea.is_open;
        is_open.then(|| (run.task.clone(), idea.earlier.take()))
    });
    let Some((task, earlier)) = of_the_session.flatten() else {
        return;
    };
    let given = tasks::change_explain(daemon, session, &task, |explain| {
        let has_no_answer = explain.as_ref().is_some_and(|own| !own.is_over());
        if has_no_answer || earlier.is_some() {
            *explain = earlier;
        }
        Ok(())
    });
    if let Err(error) = given {
        tracing::warn!(error = error.message, "a question before a PR is lost");
    }
}

pub fn answered(daemon: &Arc<Daemon>, run: &TaskRun, before: &ExplainState, now: &ExplainBack) {
    match (&now.state, before) {
        (ExplainState::Right { .. }, ExplainState::Checking { is_second, .. }) => {
            let outcome = if *is_second {
                Outcome::Close
            } else {
                Outcome::Right
            };
            counts(daemon, run, outcome, now.seconds);
            clears(daemon, run);
        }
        (ExplainState::Skipped { .. }, ExplainState::OneGap { .. }) => {
            counts(daemon, run, Outcome::Wrong, now.seconds);
        }
        (ExplainState::Skipped { .. }, ExplainState::Open) => {
            let skipped = What::Skipped {
                question: Question::ExplainBack,
                debt: None,
                how: Some(HowSkipped::Skipped),
                seconds: Some(now.seconds),
            };
            record(daemon, run, skipped);
        }
        _ => {}
    }
    if now.is_over() {
        goes_on(daemon, run, EXPLAIN);
    }
}

fn counts(daemon: &Arc<Daemon>, run: &TaskRun, outcome: Outcome, seconds: u32) {
    let answer = Answer {
        question: Question::ExplainBack,
        ability: Ability::Understanding,
        outcome,
        confidence: None,
        seconds,
    };
    record(daemon, run, What::Answered(answer));
}

fn clears(daemon: &Arc<Daemon>, run: &TaskRun) {
    let Some(own) = &run.learns else {
        return;
    };
    let cleared = match clear(daemon, &explained(own)) {
        Ok(cleared) => cleared,
        Err(error) => {
            tracing::warn!(error = error.message, "can't clear what you explained");
            return;
        }
    };
    daemon.change_run(&run.session, |run| {
        if let Some(own) = &mut run.learns {
            own.cleared = cleared;
        }
    });
}

fn explained(own: &LearningRun) -> Explained<'_> {
    let files = own.topic.files.iter().filter_map(|path| {
        Some(RepoFile {
            repo: own.topic.repo.clone()?,
            path: path.clone(),
        })
    });
    Explained {
        picked: match &own.why {
            Some(WhySuggested::Skipped { debt, .. }) => Some(debt),
            _ => None,
        },
        files: files.collect(),
        concepts: &own.topic.concepts,
    }
}
