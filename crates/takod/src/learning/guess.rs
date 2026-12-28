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
use crate::params::field;
use crate::tasks;

pub const PREDICT: &str = "predict";
pub const COMPARE: &str = "compare";
const WHICH_FILES: &str = "Which files will this touch?";
const NOT_OPEN: &str = "This question is closed.";
const NO_ANSWER: &str = "Say what you think, or press I don't know.";

pub fn ask_when_its_time(daemon: &Daemon, session: &SessionId) {
    let Some(run) = daemon.runs().get(session) else {
        return;
    };
    if !is_time(&run) || run.learning.asks_for_a_guess(&run.for_task.found) != AsksYou::Now {
        return;
    }
    let guess = Guess {
        question: WHICH_FILES.to_string(),
        answer_with: AnswerWith::Files,
        state: GuessState::Open,
        seconds: 0,
        arms_before: run.arms.iter().map(|arm| arm.arm.clone()).collect(),
    };
    tasks::ask_for_a_guess(daemon, session, &run.task, guess);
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
        if !guess.is_open() {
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
