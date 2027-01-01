use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::learner::{Ability, HowSkipped, Question};
use tako_protocol::learning_session::{
    self as protocol, PretestAnswer, PretestReply, PretestScore, ShownAt, TaskPretestParams, Topic,
    YouSaid,
};
use tako_protocol::storage::RepoId;
use tako_protocol::task::Confidence;
use tako_protocol::types::{Empty, SessionId};

use super::learning_run::{LearningRun, record};
use super::trace::{self, AboutTheGuess};
use super::{MOST_CONCEPTS, MOST_FILES, PRETEST, is_in, prompt};
use crate::daemon::Daemon;
use crate::learner::events::{Answer, Outcome, What};
use crate::learning::{self, CoachPart};
use crate::loops::record::TaskRun;
use crate::loops::run::RunState;
use crate::loops::runner;
use crate::params::field;

const NOT_ASKED_NOW: &str = "tako doesn't wait for this now. End your turn.";
const NOT_OPEN: &str = "This question is closed.";
const ANSWER_FIRST: &str = "Answer the question first, or skip it.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "is")]
pub enum Pretest {
    Coming,
    NotReady,
    Asked(Asked),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    pub by: ArmId,
    pub questions: Vec<AskedQuestion>,
    pub look_for: String,
    #[serde(default)]
    pub said: Vec<Said>,
    #[serde(default)]
    pub is_skipped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskedQuestion {
    pub text: String,
    pub ability: Ability,
    pub choices: Vec<String>,
    pub right: usize,
    pub answer: String,
    pub at: ShownAt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub you: YouSaid,
    pub confidence: Option<Confidence>,
}

pub struct FromTheCoach {
    pub questions: Vec<AskedQuestion>,
    pub concepts: Vec<String>,
    pub look_for: String,
    pub about_the_guess: Option<AboutTheGuess>,
}

pub struct AnsweredFirst {
    pub question: String,
    pub answer: String,
    pub you: YouSaid,
    pub confidence: Option<Confidence>,
}

enum Then {
    Records(What),
    GoesOn,
    SkipsIt,
}

impl Pretest {
    pub fn texts(&mut self) -> Vec<&mut String> {
        let Pretest::Asked(asked) = self else {
            return Vec::new();
        };
        let mut texts = vec![&mut asked.look_for];
        for own in &mut asked.questions {
            texts.extend([&mut own.text, &mut own.answer]);
            texts.extend(&mut own.choices);
            texts.push(match &mut own.at {
                ShownAt::Code(line) => &mut line.path,
                ShownAt::Page { url } => url,
            });
        }
        texts
    }
}

impl Asked {
    fn open(&self) -> Option<&AskedQuestion> {
        self.questions.get(self.said.len())
    }

    fn takes(&mut self, question: usize, said: Said) -> Result<AskedQuestion, RpcError> {
        let open = self.open().filter(|_| question == self.said.len());
        let open = open.cloned().ok_or_else(closed)?;
        self.said.push(said);
        Ok(open)
    }

    fn replied(&mut self, reply: PretestReply, seconds: u32) -> Result<Then, RpcError> {
        match reply {
            PretestReply::Pick {
                question,
                choice,
                confidence,
            } => {
                let open = self.open().ok_or_else(closed)?;
                if choice >= open.choices.len() {
                    return Err(closed());
                }
                let (you, outcome) = if choice == open.right {
                    (YouSaid::Right, Outcome::Right)
                } else {
                    (YouSaid::Wrong, Outcome::Wrong)
                };
                let confidence = Some(confidence);
                let asked = self.takes(question, Said { you, confidence })?;
                let answered = What::Answered(Answer {
                    question: Question::Pretest,
                    ability: asked.ability,
                    outcome,
                    confidence,
                    seconds,
                });
                Ok(Then::Records(answered))
            }
            PretestReply::DontKnow { question } => {
                let said = Said {
                    you: YouSaid::DontKnow,
                    confidence: None,
                };
                let asked = self.takes(question, said)?;
                let gap = What::Gap {
                    question: Question::Pretest,
                    ability: asked.ability,
                    seconds,
                };
                Ok(Then::Records(gap))
            }
            PretestReply::Skip if self.open().is_none() || self.is_skipped => Ok(Then::GoesOn),
            PretestReply::Skip => {
                self.is_skipped = true;
                Ok(Then::SkipsIt)
            }
            PretestReply::GoOn if self.open().is_some() => {
                Err(RpcError::invalid_request(ANSWER_FIRST))
            }
            PretestReply::GoOn => Ok(Then::GoesOn),
        }
    }

    fn shown(&self) -> protocol::Pretest {
        if let Some(open) = self.open() {
            return protocol::Pretest::Asks {
                question: self.said.len(),
                of: self.questions.len(),
                text: open.text.clone(),
                choices: open.choices.clone(),
            };
        }
        let answers = self.questions.iter().zip(&self.said);
        protocol::Pretest::Shows {
            answers: answers
                .map(|(asked, said)| PretestAnswer {
                    you: said.you,
                    answer: asked.answer.clone(),
                    at: asked.at.clone(),
                })
                .collect(),
            look_for: self.look_for.clone(),
        }
    }
}

fn closed() -> RpcError {
    RpcError::invalid_request(NOT_OPEN)
}

fn is_now(run: &TaskRun) -> bool {
    is_in(run, PRETEST)
}

fn of(run: &TaskRun) -> Option<&Pretest> {
    run.learns.as_ref()?.pretest.as_ref()
}

pub fn still_decides(run: &TaskRun) -> bool {
    let is_settled = match of(run) {
        Some(Pretest::Asked(asked)) => asked.open().is_none() || asked.is_skipped,
        Some(Pretest::NotReady) => true,
        Some(Pretest::Coming) | None => false,
    };
    !is_settled && run.run.is_up_to(PRETEST)
}

pub fn comes_first(run: &TaskRun) -> bool {
    let is_going = matches!(
        run.run.state,
        RunState::Running | RunState::WaitsForYourPart
    );
    is_going && still_decides(run)
}

pub fn is_still_to_come(run: &TaskRun) -> bool {
    is_now(run) && of(run).is_none_or(|own| *own == Pretest::Coming)
}

pub fn shown(run: &TaskRun) -> Option<protocol::Pretest> {
    if !is_now(run) {
        return None;
    }
    Some(match of(run)? {
        Pretest::Coming => protocol::Pretest::Coming,
        Pretest::NotReady => protocol::Pretest::NotReady,
        Pretest::Asked(asked) => asked.shown(),
    })
}

pub fn score(run: &TaskRun) -> Option<PretestScore> {
    let Some(Pretest::Asked(asked)) = of(run) else {
        return None;
    };
    let is_over = !asked.is_skipped && asked.open().is_none() && !is_now(run);
    let was_right = |said: &&Said| said.you == YouSaid::Right;
    is_over.then(|| PretestScore {
        right: asked.said.iter().filter(was_right).count(),
        of: asked.said.len(),
    })
}

pub fn answers(run: &TaskRun) -> Vec<AnsweredFirst> {
    let Some(Pretest::Asked(asked)) = of(run) else {
        return Vec::new();
    };
    let answers = asked.questions.iter().zip(&asked.said);
    let answers = answers.map(|(asked, said)| AnsweredFirst {
        question: asked.text.clone(),
        answer: asked.answer.clone(),
        you: said.you,
        confidence: said.confidence,
    });
    answers.collect()
}

pub fn is_kept_from_you(run: &TaskRun, arm: &ArmId) -> bool {
    is_now(run)
        && match of(run) {
            Some(Pretest::Asked(asked)) => asked.by == *arm && asked.open().is_some(),
            Some(Pretest::Coming) => {
                let coach = run.learning.coach.as_ref();
                coach.is_some_and(|coach| coach.arm == *arm)
            }
            Some(Pretest::NotReady) | None => false,
        }
}

pub fn asks_when_it_is_time(daemon: &Arc<Daemon>, session: &SessionId) {
    let starts = daemon.change_run(session, |run| {
        if !is_now(run) || of(run).is_some() {
            return None;
        }
        run.learns.as_mut()?.pretest = Some(Pretest::Coming);
        Some(run.clone())
    });
    if let Some(run) = starts.flatten() {
        tokio::spawn(coach_asks(Arc::clone(daemon), run));
    }
}

async fn coach_asks(daemon: Arc<Daemon>, run: TaskRun) {
    let Some(own) = &run.learns else {
        return;
    };
    let weakest = daemon.learner().weakest_ability(&own.topic);
    let guess = learning::first_guess(&daemon, &run);
    let text = |_: &[String]| prompt::ask_first(own, guess.as_ref(), weakest);
    let part = CoachPart::AsksFirst;
    let asks = async {
        let told = learning::tell_the_coach(&daemon, &run, part, Ability::Understanding, text);
        if let Err(error) = told.await {
            tracing::warn!(error = error.message, "the Coach can't ask the pretest");
            isnt_ready(&daemon, &run);
        }
    };
    let is_late = async {
        tokio::time::sleep(daemon.config().coach.for_a_pretest).await;
        isnt_ready(&daemon, &run);
    };
    tokio::join!(asks, is_late);
}

pub fn isnt_ready(daemon: &Daemon, asked_in: &TaskRun) {
    let is_new = daemon.change_run(&asked_in.session, |run| {
        let is_coming = of(run) == Some(&Pretest::Coming) && run.task == asked_in.task;
        if let Some(own) = run.learns.as_mut().filter(|_| is_coming) {
            own.pretest = Some(Pretest::NotReady);
        }
        is_coming
    });
    if is_new == Some(true) {
        learning::the_coach_rests(daemon, &asked_in.session, CoachPart::AsksFirst);
    }
}

pub fn is_asked(daemon: &Daemon, arm: &ArmId, asks: FromTheCoach) -> Result<(), String> {
    let (run, _) = learning::coach_of(daemon, arm).ok_or(NOT_ASKED_NOW)?;
    let weakest = run.learns.as_ref();
    let weakest = weakest.and_then(|own| daemon.learner().weakest_ability(&own.topic));
    let trains = |ability| asks.questions.iter().any(|own| own.ability == ability);
    if let Some(ability) = weakest.filter(|ability| !trains(*ability)) {
        let name = prompt::name_of(ability);
        return Err(format!("Give one question with ability {name}."));
    }
    let own = run.learns.as_ref().ok_or(NOT_ASKED_NOW)?;
    let topic = named_by_the_coach(daemon, own, &asks);
    let level = daemon
        .learner()
        .level_of(&trace::whole_topic(own.trace.as_ref(), &topic));
    let is_taken = daemon.change_run(&run.session, |run| {
        let is_coming = is_still_to_come(run);
        let own = run.learns.as_mut().filter(|_| is_coming)?;
        own.topic = topic;
        own.level = level;
        if let Some(trace) = &mut own.trace {
            trace.about_the_guess = asks.about_the_guess;
        }
        own.pretest = Some(Pretest::Asked(Asked {
            by: arm.clone(),
            questions: asks.questions,
            look_for: asks.look_for,
            said: Vec::new(),
            is_skipped: false,
        }));
        Some(())
    });
    is_taken.flatten().ok_or(NOT_ASKED_NOW)?;
    learning::the_coach_rests(daemon, &run.session, CoachPart::AsksFirst);
    Ok(())
}

fn named_by_the_coach(daemon: &Daemon, own: &LearningRun, asks: &FromTheCoach) -> Topic {
    let mut topic = own.topic.clone();
    if topic.concepts.is_empty() {
        let known = |name: &String| daemon.learner().known_name_of(name);
        let concepts = asks.concepts.iter().take(MOST_CONCEPTS);
        topic.concepts = concepts.map(known).collect();
    }
    if topic.files.is_empty()
        && own.trace.is_none()
        && let Some((repo, files)) = files_that_show_it(&asks.questions, topic.repo.as_ref())
    {
        topic.repo = Some(repo);
        topic.files = files;
    }
    topic
}

fn files_that_show_it(
    questions: &[AskedQuestion],
    of_the_topic: Option<&RepoId>,
) -> Option<(RepoId, Vec<String>)> {
    let lines = || {
        questions.iter().filter_map(|own| match &own.at {
            ShownAt::Code(line) => Some(line),
            ShownAt::Page { .. } => None,
        })
    };
    let repo = of_the_topic.or_else(|| lines().next().map(|line| &line.repo))?;
    let mut files: Vec<String> = Vec::new();
    for line in lines().filter(|line| line.repo == *repo) {
        if !files.contains(&line.path) {
            files.push(line.path.clone());
        }
    }
    files.truncate(MOST_FILES);
    (!files.is_empty()).then(|| (repo.clone(), files))
}

pub async fn answer(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = TaskPretestParams {
        session: field(params.as_ref(), "session")?,
        task: field(params.as_ref(), "task")?,
        reply: field(params.as_ref(), "reply")?,
        seconds: field(params.as_ref(), "seconds")?,
    };
    let replied = daemon.change_run(&params.session, |run| {
        if run.task != params.task || !is_now(run) {
            return Err(closed());
        }
        let pretest = run.learns.as_mut().and_then(|own| own.pretest.as_mut());
        let then = match pretest {
            Some(Pretest::Asked(asked)) => asked.replied(params.reply, params.seconds)?,
            Some(Pretest::NotReady) => Then::GoesOn,
            Some(Pretest::Coming) | None => return Err(closed()),
        };
        Ok((run.clone(), then))
    });
    let (run, then) = replied.ok_or_else(closed)??;
    match then {
        Then::Records(what) => {
            record(&daemon, &run, what);
            return Ok(Empty {});
        }
        Then::SkipsIt => {
            let skipped = What::Skipped {
                question: Question::Pretest,
                debt: None,
                how: Some(HowSkipped::Skipped),
                seconds: Some(params.seconds),
            };
            record(&daemon, &run, skipped);
        }
        Then::GoesOn => {}
    }
    runner::goes_on_after_your_part(&daemon, &run).await?;
    Ok(Empty {})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked() -> Asked {
        let question = |text: &str| AskedQuestion {
            text: text.to_string(),
            ability: Ability::Debugging,
            choices: ["Twice", "Once", "Never"].map(str::to_string).to_vec(),
            right: 1,
            answer: "It is saved once.".to_string(),
            at: ShownAt::Page {
                url: "https://example.com/keys".to_string(),
            },
        };
        Asked {
            by: ArmId("coach-1".to_string()),
            questions: vec![question("What is saved?"), question("And then?")],
            look_for: "who makes the key".to_string(),
            said: Vec::new(),
            is_skipped: false,
        }
    }

    fn pick(question: usize, choice: usize) -> PretestReply {
        PretestReply::Pick {
            question,
            choice,
            confidence: Confidence::Certain,
        }
    }

    fn recorded(then: Result<Then, RpcError>) -> What {
        match then {
            Ok(Then::Records(what)) => what,
            _ => panic!("nothing is saved"),
        }
    }

    #[test]
    fn each_answer_counts_once_and_in_order() {
        let mut asked = asked();

        let What::Answered(first) = recorded(asked.replied(pick(0, 1), 4)) else {
            panic!("it isn't an answer");
        };
        assert_eq!(first.outcome, Outcome::Right);
        assert_eq!(first.ability, Ability::Debugging);
        assert_eq!(first.confidence, Some(Confidence::Certain));

        assert!(asked.replied(pick(0, 1), 4).is_err());
        assert!(asked.replied(pick(1, 3), 4).is_err());
        let What::Answered(second) = recorded(asked.replied(pick(1, 0), 4)) else {
            panic!("it isn't an answer");
        };
        assert_eq!(second.outcome, Outcome::Wrong);
        assert!(asked.replied(pick(2, 0), 4).is_err());
    }

    #[test]
    fn the_answers_show_only_after_the_last_question() {
        let mut asked = asked();
        let text = |asked: &Asked| serde_json::to_string(&asked.shown()).unwrap();

        assert!(asked.replied(PretestReply::GoOn, 0).is_err());
        asked
            .replied(PretestReply::DontKnow { question: 0 }, 4)
            .unwrap();
        assert!(!text(&asked).contains("It is saved once."));
        asked.replied(pick(1, 1), 4).unwrap();

        assert!(text(&asked).contains("It is saved once."));
        assert!(matches!(
            asked.replied(PretestReply::GoOn, 0),
            Ok(Then::GoesOn)
        ));
    }

    #[test]
    fn a_skip_is_saved_once() {
        let mut asked = asked();

        let first = asked.replied(PretestReply::Skip, 2);
        let second = asked.replied(PretestReply::Skip, 2);

        assert!(matches!(first, Ok(Then::SkipsIt)));
        assert!(matches!(second, Ok(Then::GoesOn)));
    }
}
