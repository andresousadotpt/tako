use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::guess::{
    AnswerWith, Guess, GuessAnswer, GuessReply, GuessState, TaskAnswerParams,
};
use tako_protocol::types::{Empty, SessionId};

use super::follow;
use super::of_run::AsksYou;
use crate::daemon::Daemon;
use crate::loops::record::TaskRun;
use crate::loops::run::RunState;
use crate::loops::start::capitalized;
use crate::params::field;
use crate::tasks;

pub const PREDICT: &str = "predict";
pub const COMPARE: &str = "compare";
const WHICH_FILES: &str = "Which files will this touch?";
const TOO_LATE: &str = "The user has a question already, so tako didn't ask yours. End your turn.";
const NOT_OPEN: &str = "This question is closed.";
const NO_ANSWER: &str = "Say what you think, or press I don't know.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhoAsks {
    TheLoop,
    TheCoach,
}

pub fn ask_when_it_is_time(daemon: &Daemon, session: &SessionId) -> Option<WhoAsks> {
    let run = daemon.runs().get(session)?;
    if !is_time(&run) || run.learning.asks_for_a_guess(&run.for_task.found) != AsksYou::Now {
        return None;
    }
    let (who, question, answer_with, state) = match &run.learning.question {
        Some(own) => (
            WhoAsks::TheLoop,
            own.clone(),
            AnswerWith::Words,
            GuessState::Open,
        ),
        None => (
            WhoAsks::TheCoach,
            String::new(),
            AnswerWith::Files,
            GuessState::Coming,
        ),
    };
    let guess = Guess {
        question,
        answer_with,
        state,
        seconds: 0,
        arms_before: run.arms_before(PREDICT),
        found_by: (who == WhoAsks::TheLoop)
            .then(|| found_by(daemon, &run))
            .flatten(),
    };
    tasks::ask_for_a_guess(daemon, session, &run.task, guess).then_some(who)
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
    }
}
