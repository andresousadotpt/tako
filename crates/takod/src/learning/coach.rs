use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::evidence::Evidence;
use tako_protocol::guess::{AnswerWith, Guess};
use tako_protocol::learner::Ability;
use tako_protocol::types::SessionId;

use super::blank;
use super::coach_prompt::{self, ASK};
use super::compare::{self, Verdict};
use super::evidence;
use super::explain::{self, Checked};
use super::guess::{self, COMPARE, PREDICT};
use super::reasons::Reason;
use super::side_arm::Told;
use crate::daemon::Daemon;
use crate::learning_session;
use crate::loops::changes::{self, Diff};
use crate::loops::record::{RunArmState, TaskRun};
use crate::loops::runner;

const COACH: &str = "coach";
const BETWEEN_LOOKS: Duration = Duration::from_millis(200);
const NOT_ASKED_NOW: &str = "tako doesn't wait for this now. End your turn.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coach {
    pub arm: ArmId,
    pub prompt: String,
    pub part: CoachPart,
    pub ability: Ability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoachPart {
    Asks,
    Rests,
    Judges,
    AsksWhy,
    ChecksWhy,
    ReadsTheBlank,
    ChecksYourPart,
    AsksFirst,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThenAsks {
    Nothing,
    WhyItsSafe,
    ReasonsWhyItsSafe,
    TheIdea,
}

pub async fn asks(daemon: Arc<Daemon>, session: SessionId) {
    let Some(run) = daemon.runs().get(&session) else {
        return;
    };
    let started = |arm: &ArmId, prompt: &str| {
        let coach = Coach {
            arm: arm.clone(),
            prompt: prompt.to_string(),
            part: CoachPart::Asks,
            ability: Ability::Understanding,
        };
        daemon.change_run(&session, |run| run.learning.coach = Some(coach));
    };
    let ask = match &run.learning.question {
        Some(own) => coach_prompt::give_choices(own),
        None => ASK.to_string(),
    };
    let starts = async {
        let start =
            runner::start_beside_the_loop(&daemon, &run, COACH, PREDICT, &ask, &[], started);
        if let Err(error) = start.await {
            tracing::warn!(error = error.message, %session, "the Coach can't start");
            asks_no_more(&daemon, &run);
        }
    };
    let is_late = async {
        tokio::time::sleep(daemon.config().coach.for_a_question).await;
        asks_no_more(&daemon, &run);
    };
    tokio::join!(starts, is_late);
}

pub async fn is_there_for_yes_or_no(daemon: Arc<Daemon>, session: SessionId) {
    let Some(run) = daemon.runs().get(&session) else {
        return;
    };
    let is_there = runner::has_an_arm(&daemon, &run, COACH).await;
    if !is_the_newest(&daemon, &run) {
        return;
    }
    if is_there {
        guess::ask_without_the_coach(&daemon, &session);
    } else {
        guess::ask_about_files(&daemon, &session);
    }
}

fn asks_no_more(daemon: &Arc<Daemon>, run: &TaskRun) {
    if is_the_newest(daemon, run) {
        goes_from(daemon, &run.session, CoachPart::Asks);
        guess::ask_without_the_coach(daemon, &run.session);
    }
}

pub fn is_the_newest(daemon: &Daemon, run: &TaskRun) -> bool {
    let newest = daemon.runs().get(&run.session);
    newest.is_some_and(|newest| newest.task == run.task)
}

pub fn goes_from(daemon: &Daemon, session: &SessionId, part: CoachPart) -> bool {
    let changed = daemon.change_run(session, |run| {
        let coach = run.learning.coach.as_mut();
        coach
            .filter(|coach| coach.part == part)
            .map(|coach| coach.part = CoachPart::Rests)
    });
    changed.flatten().is_some()
}

pub fn coach_of(daemon: &Daemon, arm: &ArmId) -> Option<(TaskRun, Coach)> {
    let is_the_coach = |run: &TaskRun| {
        let coach = run.learning.coach.as_ref();
        coach.is_some_and(|coach| coach.arm == *arm)
    };
    let session = daemon.runs().session_where(is_the_coach)?;
    let run = daemon.runs().get(&session)?;
    let coach = run.learning.coach.clone()?;
    Some((run, coach))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    Choices,
    Reasons,
    OnlyTheQuestion,
}

pub fn wanted_from(daemon: &Daemon, arm: &ArmId) -> Option<Wanted> {
    let (run, coach) = coach_of(daemon, arm)?;
    Some(match coach.part {
        CoachPart::AsksWhy if run.learning.why_is_a_pick => Wanted::Reasons,
        CoachPart::AsksWhy => Wanted::OnlyTheQuestion,
        _ => Wanted::Choices,
    })
}

pub fn ask(
    daemon: &Daemon,
    arm: &ArmId,
    question: String,
    choices: Vec<String>,
    ability: Ability,
) -> Result<(), String> {
    let (run, coach) = coach_of(daemon, arm).ok_or(NOT_ASKED_NOW)?;
    if coach.part == CoachPart::AsksWhy {
        goes_from(daemon, &run.session, CoachPart::AsksWhy);
        explain::is_asked(daemon, &run, question);
        return Ok(());
    }
    let (question, ability) = match &run.learning.question {
        Some(own) => (own.clone(), run.learning.ability()),
        None => (question, ability),
    };
    let answer_with = AnswerWith::Choice { choices };
    guess::open(daemon, &run.session, question, answer_with).map_err(|error| error.message)?;
    goes_from(daemon, &run.session, CoachPart::Asks);
    daemon.change_run(&run.session, |run| {
        if let Some(coach) = &mut run.learning.coach {
            coach.ability = ability;
        }
    });
    Ok(())
}

pub fn ask_with_reasons(
    daemon: &Daemon,
    arm: &ArmId,
    question: String,
    reasons: Vec<Reason>,
) -> Result<(), String> {
    let (run, _) = coach_of(daemon, arm)
        .filter(|(_, coach)| coach.part == CoachPart::AsksWhy)
        .ok_or(NOT_ASKED_NOW)?;
    explain::is_asked_with_reasons(daemon, &run, arm, question, reasons);
    goes_from(daemon, &run.session, CoachPart::AsksWhy);
    Ok(())
}

pub fn answered(daemon: &Arc<Daemon>, arm: &ArmId, checked: Checked) -> Result<ThenAsks, String> {
    let (run, coach) = coach_of(daemon, arm).ok_or(NOT_ASKED_NOW)?;
    match coach.part {
        CoachPart::ReadsTheBlank => blank::is_read(daemon, &run, &checked)?,
        CoachPart::ChecksYourPart => {
            blank::is_checked(daemon, &run, checked)?;
            if learning_session::asks_with_the_check(daemon, &run) {
                return Ok(ThenAsks::TheIdea);
            }
        }
        _ => explain::check(daemon, arm, checked)?,
    }
    Ok(ThenAsks::Nothing)
}

pub fn ended(daemon: &Arc<Daemon>, arm: &ArmId, how: RunArmState) -> bool {
    let Some((run, coach)) = coach_of(daemon, arm) else {
        return false;
    };
    if how == RunArmState::Done && daemon.arms().has_a_prompt(arm) {
        return true;
    }
    match coach.part {
        CoachPart::Asks => asks_no_more(daemon, &run),
        CoachPart::Judges if daemon.is_stopping() => {}
        CoachPart::Judges => gave_no_verdict(daemon, &run.session),
        CoachPart::AsksWhy => explain::asks_no_more(daemon, &run),
        CoachPart::ChecksWhy => explain::gave_no_answer(daemon, &run),
        CoachPart::ReadsTheBlank => blank::opens(daemon, &run),
        CoachPart::ChecksYourPart if daemon.is_stopping() => {}
        CoachPart::ChecksYourPart => blank::isnt_checked(daemon, &run),
        CoachPart::AsksFirst if daemon.is_stopping() => {}
        CoachPart::AsksFirst => learning_session::isnt_ready(daemon, &run),
        CoachPart::Rests => {}
    }
    true
}

pub async fn judges(daemon: &Arc<Daemon>, run: &TaskRun, guess: &Guess) {
    let evidence = compare::evidence_of(daemon, run);
    let can_judge = has_a_coach(daemon, run) || can_start_to_judge(run, guess);
    if !can_judge || still_looks_for_the_cause(run, &evidence) {
        return compare::show_unchecked(daemon, run, guess).await;
    }
    let that_counts = evidence::that_counts(&evidence);
    let text = |diffs: &[String]| coach_prompt::judge(guess, diffs, &that_counts);
    let ability = run.learning.ability();
    if let Err(error) = tell(daemon, run, CoachPart::Judges, ability, text).await {
        tracing::warn!(error = error.message, "the Coach can't check a guess");
        goes_from(daemon, &run.session, CoachPart::Judges);
        return compare::show_unchecked(daemon, run, guess).await;
    }
    stops_waiting_for_a_verdict(daemon, run).await;
}

fn has_a_coach(daemon: &Daemon, run: &TaskRun) -> bool {
    let newest = daemon.runs().get(&run.session);
    newest.is_some_and(|newest| newest.learning.coach.is_some())
}

fn can_start_to_judge(run: &TaskRun, guess: &Guess) -> bool {
    run.learning.question.is_some() || guess.answer_with == AnswerWith::YesOrNo
}

fn still_looks_for_the_cause(run: &TaskRun, evidence: &[Evidence]) -> bool {
    run.learning.looks_for_a_cause() && !evidence.iter().any(Evidence::is_the_cause)
}

pub async fn tell(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
    part: CoachPart,
    ability: Ability,
    text: impl Fn(&[String]) -> String,
) -> Result<(), RpcError> {
    until_the_question_is_asked(daemon, &run.session).await;
    until_your_part_is_checked(daemon, &run.session).await;
    let known = daemon.runs().get(&run.session);
    let known = known.and_then(|run| run.learning.coach);
    let diffs = changes::diffs(daemon, run).await;
    let Some(coach) = known else {
        return starts(daemon, run, part, ability, &text(&[]), &diffs).await;
    };
    let told = Told {
        arm: &coach.arm,
        first_prompt: &coach.prompt,
    };
    let takes_the_part = || {
        daemon.change_run(&run.session, |run| {
            if let Some(coach) = &mut run.learning.coach {
                coach.part = part;
            }
        });
    };
    told.hears(daemon, run, &diffs, text, takes_the_part).await
}

async fn until_the_question_is_asked(daemon: &Daemon, session: &SessionId) {
    let is_coming = || {
        let guess = daemon.task(session)?.guess?;
        Some(guess.is_coming())
    };
    while is_coming() == Some(true) {
        tokio::time::sleep(BETWEEN_LOOKS).await;
    }
}

pub async fn until_your_guess_is_judged(daemon: &Daemon, session: &SessionId) {
    let waits = || {
        let task = daemon.task(session)?;
        Some(explain::gets_a_verdict(&task))
    };
    let judged = async {
        while waits() == Some(true) {
            tokio::time::sleep(BETWEEN_LOOKS).await;
        }
    };
    let longest = daemon.config().coach.for_a_verdict + BETWEEN_LOOKS;
    tokio::time::timeout(longest, judged).await.ok();
}

async fn until_your_part_is_checked(daemon: &Daemon, session: &SessionId) {
    let checks = || {
        let coach = daemon.runs().get(session)?.learning.coach?;
        Some(coach.part == CoachPart::ChecksYourPart)
    };
    while checks() == Some(true) {
        tokio::time::sleep(BETWEEN_LOOKS).await;
    }
}

async fn starts(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
    part: CoachPart,
    ability: Ability,
    text: &str,
    diffs: &[Diff],
) -> Result<(), RpcError> {
    let last = run.stage_after_the_result(COMPARE);
    let last = last.ok_or_else(|| RpcError::not_found("stage", COMPARE))?;
    let started = |arm: &ArmId, prompt: &str| {
        let coach = Coach {
            arm: arm.clone(),
            prompt: prompt.to_string(),
            part,
            ability,
        };
        daemon.change_run(&run.session, |run| run.learning.coach = Some(coach));
    };
    runner::start_beside_the_loop(daemon, run, COACH, last, text, diffs, started).await
}

async fn stops_waiting_for_a_verdict(daemon: &Arc<Daemon>, run: &TaskRun) {
    tokio::time::sleep(daemon.config().coach.for_a_verdict).await;
    if is_the_newest(daemon, run) {
        gave_no_verdict(daemon, &run.session);
    }
}

pub fn gave_no_verdict(daemon: &Arc<Daemon>, session: &SessionId) {
    if !goes_from(daemon, session, CoachPart::Judges) {
        return;
    }
    let guess = daemon.task(session).and_then(|task| task.guess);
    let (Some(run), Some(guess)) = (daemon.runs().get(session), guess) else {
        return;
    };
    let daemon = Arc::clone(daemon);
    tokio::spawn(async move { compare::show_unchecked(&daemon, &run, &guess).await });
}

pub async fn judge(
    daemon: &Arc<Daemon>,
    arm: &ArmId,
    verdict: Verdict,
) -> Result<ThenAsks, String> {
    let (run, coach) = coach_of(daemon, arm)
        .filter(|(_, coach)| coach.part == CoachPart::Judges)
        .ok_or(NOT_ASKED_NOW)?;
    let task = daemon.task(&run.session);
    let guess = task.and_then(|task| task.guess).ok_or(NOT_ASKED_NOW)?;
    let checked = compare::Checked::of(daemon, &run, &guess, verdict).await?;
    if !goes_from(daemon, &run.session, CoachPart::Judges) {
        return Err(NOT_ASKED_NOW.to_string());
    }
    checked.show(daemon, &run, &guess, coach.ability);
    if learning_session::asks_with_the_verdict(daemon, &run) {
        return Ok(ThenAsks::TheIdea);
    }
    Ok(explain::asks_next(daemon, &run))
}
