use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::guess::{
    AnswerWith, Guess, GuessAnswer, GuessReply, GuessState, TaskAnswerParams, YES_OR_NO,
};
use tako_protocol::learner::Question;
use tako_protocol::types::{Empty, SessionId};

use super::coach_prompt::in_words;
use super::follow;
use super::friction::{self, Form};
use super::of_run::AsksYou;
use crate::daemon::Daemon;
use crate::learner;
use crate::learner::events::{Event, What};
use crate::loops::record::TaskRun;
use crate::loops::run::RunState;
use crate::loops::start::capitalized;
use crate::params::field;
use crate::tasks;

pub const PREDICT: &str = "predict";
pub const COMPARE: &str = "compare";
const WHICH_FILES: &str = "Which files will this touch?";
const CHANGES_THE_API: &str = "Will this change the API?";
const TOO_LATE: &str = "The user has a question already, so tako didn't ask yours. End your turn.";
const NOT_OPEN: &str = "This question is closed.";
const NO_ANSWER: &str = "Say what you think, or press I don't know.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhoAsks {
    TheLoop,
    TheCoach,
    TakoWithACoach,
}

pub fn ask_when_it_is_time(daemon: &Arc<Daemon>, session: &SessionId) -> Option<WhoAsks> {
    let run = daemon.runs().get(session)?;
    if !is_time(&run) || run.learning.asks_for_a_guess(&run.for_task.found) != AsksYou::Now {
        return None;
    }
    let task = daemon.task(session).filter(|task| task.task == run.task)?;
    if task.guess.is_some() || run.learning.is_left_out {
        return None;
    }
    let question = run.learning.guess_type();
    let form = friction::of_the_next(daemon, &run, question);
    if form == Form::NotThisTime {
        leave_out(daemon, &run, question);
        return None;
    }
    let is_easier = form == Form::Easier;
    let own = run.learning.question.clone();
    let (who, question, answer_with) = match (own, is_easier) {
        (Some(own), false) => (WhoAsks::TheLoop, own, AnswerWith::Words),
        (Some(own), true) => (WhoAsks::TheCoach, own, AnswerWith::Words),
        (None, false) => (
            WhoAsks::TheCoach,
            WHICH_FILES.to_string(),
            AnswerWith::Files,
        ),
        (None, true) => (
            WhoAsks::TakoWithACoach,
            CHANGES_THE_API.to_string(),
            AnswerWith::YesOrNo,
        ),
    };
    let state = if who == WhoAsks::TheLoop {
        GuessState::Open
    } else {
        GuessState::Coming
    };
    let guess = Guess {
        question,
        answer_with,
        state,
        seconds: 0,
        arms_before: run.arms_before(PREDICT),
        found_by: run
            .learning
            .question
            .as_ref()
            .and_then(|_| found_by(daemon, &run)),
    };
    tasks::ask_for_a_guess(daemon, session, &run.task, guess).then_some(who)
}

fn leave_out(daemon: &Arc<Daemon>, run: &TaskRun, question: Question) {
    let is_first = daemon.change_run(&run.session, |run| {
        !std::mem::replace(&mut run.learning.is_left_out, true)
    });
    if is_first != Some(true) {
        return;
    }
    let event =
        Event::now(What::NotAsked { question }).in_task(&run.session, Some(run.task.clone()));
    let repo = run.places.first().map(|(repo, _)| repo);
    if let Err(error) = learner::record(daemon, repo, event) {
        tracing::warn!(%error, "can't save that tako left a question out");
    }
}

fn found_by(daemon: &Daemon, run: &TaskRun) -> Option<String> {
    let plan = daemon.task(&run.session)?.plan?;
    let last = run.last_stage_with_arms_before(COMPARE)?;
    let stage = capitalized(last);
    let mut arms = plan.arms.into_iter();
    let arm = arms.find(|arm| arm.stage == stage && arm.off.is_none())?;
    Some(arm.name)
}

pub fn cant_wait_for_the_coach(daemon: &Daemon, session: &SessionId) -> bool {
    let run = daemon.runs().get(session);
    run.is_some_and(|run| run.run.state != RunState::Running || run.is_past(COMPARE))
}

pub fn ask_without_the_coach(daemon: &Arc<Daemon>, session: &SessionId) {
    let guess = daemon.task(session).and_then(|task| task.guess);
    let Some(guess) = guess.filter(Guess::is_coming) else {
        return;
    };
    let asked = open(daemon, session, guess.question, guess.answer_with);
    if asked.is_ok() {
        tracing::info!(%session, "tako asks its own question, with nothing from the Coach");
    }
}

pub fn ask_about_files(daemon: &Arc<Daemon>, session: &SessionId) {
    let asked = open(daemon, session, WHICH_FILES.to_string(), AnswerWith::Files);
    if asked.is_ok() {
        tracing::info!(%session, "tako asks which files change, with no question from the Coach");
    }
}

pub fn open(
    daemon: &Daemon,
    session: &SessionId,
    question: String,
    answer_with: AnswerWith,
) -> Result<(), RpcError> {
    let run = daemon.runs().get(session);
    let task = run
        .map(|run| run.task)
        .ok_or_else(|| RpcError::not_found("session", &session.0))?;
    tasks::change_guess(daemon, session, &task, |guess| {
        if !guess.is_coming() {
            return Err(RpcError::invalid_request(TOO_LATE));
        }
        guess.question = question;
        guess.answer_with = answer_with;
        guess.state = GuessState::Open;
        Ok(())
    })
}

pub struct FirstGuess {
    pub question: String,
    pub answer: String,
}

pub fn first_guess(daemon: &Daemon, run: &TaskRun) -> Option<FirstGuess> {
    let guess = daemon.task(&run.session)?.guess?;
    let GuessState::Guessed { answer, .. } = &guess.state else {
        return None;
    };
    Some(FirstGuess {
        answer: in_words(&guess, answer),
        question: guess.question,
    })
}

fn is_time(run: &TaskRun) -> bool {
    run.is_past(PREDICT) && !run.is_past(COMPARE)
}

pub fn answer(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = TaskAnswerParams {
        session: field(params, "session")?,
        task: field(params, "task")?,
        reply: field(params, "reply")?,
        seconds: field(params, "seconds")?,
    };
    tasks::change_guess(daemon, &params.session, &params.task, |guess| {
        let is_a_peek = guess.is_coming() && params.reply == GuessReply::Peek;
        if !guess.is_open() && !is_a_peek {
            return Err(RpcError::invalid_request(NOT_OPEN));
        }
        guess.state = state_after(params.reply, &guess.answer_with)?;
        guess.seconds = params.seconds;
        Ok(())
    })?;
    follow(daemon, &params.session);
    Ok(Empty {})
}

fn state_after(reply: GuessReply, answer_with: &AnswerWith) -> Result<GuessState, RpcError> {
    match reply {
        GuessReply::DontKnow => Ok(GuessState::Gap),
        GuessReply::Peek => Ok(GuessState::Peeked),
        GuessReply::Guess { answer, confidence } if answers(&answer, answer_with) => {
            Ok(GuessState::Guessed { answer, confidence })
        }
        GuessReply::Guess { .. } => Err(RpcError::invalid_request(NO_ANSWER)),
    }
}

fn answers(answer: &GuessAnswer, answer_with: &AnswerWith) -> bool {
    match (answer, answer_with) {
        (GuessAnswer::Words { text }, AnswerWith::Words | AnswerWith::Choice { .. }) => {
            !text.trim().is_empty()
        }
        (GuessAnswer::Choice { choice }, AnswerWith::Choice { choices }) => *choice < choices.len(),
        (GuessAnswer::Files { files }, AnswerWith::Files) => !files.is_empty(),
        (GuessAnswer::Choice { choice }, AnswerWith::YesOrNo) => *choice < YES_OR_NO.len(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::task::Confidence;

    use super::*;

    fn guess(answer: GuessAnswer) -> GuessReply {
        GuessReply::Guess {
            answer,
            confidence: Confidence::Certain,
        }
    }

    fn words(text: &str) -> GuessReply {
        let text = text.to_string();
        guess(GuessAnswer::Words { text })
    }

    #[test]
    fn an_answer_must_fit_the_question() {
        let choices = vec!["In push()".to_string(), "Everywhere".to_string()];
        let one_of = AnswerWith::Choice { choices };
        let takes = |reply, answer_with: &AnswerWith| state_after(reply, answer_with).is_ok();
        assert!(takes(guess(GuessAnswer::Choice { choice: 1 }), &one_of));
        assert!(!takes(guess(GuessAnswer::Choice { choice: 2 }), &one_of));
        assert!(takes(words("In the queue"), &one_of));
        assert!(!takes(words("  "), &AnswerWith::Words));
        assert!(!takes(words("In the queue"), &AnswerWith::Files));
        let no_files = GuessAnswer::Files { files: Vec::new() };
        assert!(!takes(guess(no_files), &AnswerWith::Files));
        assert!(takes(GuessReply::DontKnow, &AnswerWith::Files));
        let yes_or_no = AnswerWith::YesOrNo;
        assert!(takes(guess(GuessAnswer::Choice { choice: 1 }), &yes_or_no));
        assert!(!takes(guess(GuessAnswer::Choice { choice: 2 }), &yes_or_no));
        assert!(!takes(words("Maybe"), &yes_or_no));
    }
}
