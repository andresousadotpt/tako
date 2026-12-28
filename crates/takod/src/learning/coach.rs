use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::evidence::Evidence;
use tako_protocol::guess::{AnswerWith, Guess};
use tako_protocol::learner::Ability;
use tako_protocol::types::SessionId;

use super::coach_prompt::{self, ASK};
use super::compare::{self, Verdict};
use super::evidence;
use super::guess::{self, COMPARE, PREDICT};
use crate::daemon::Daemon;
use crate::loops::record::{RunArmState, TaskRun};
use crate::loops::{changes, prompt, runner};
use crate::{arms, comeback_methods};

const COACH: &str = "coach";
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
    let starts = async {
        let start = runner::start_beside_the_loop(&daemon, &run, COACH, PREDICT, ASK, &[], started);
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

fn asks_no_more(daemon: &Arc<Daemon>, run: &TaskRun) {
    if is_the_newest(daemon, run) {
        goes_from(daemon, &run.session, CoachPart::Asks);
        guess::ask_about_files(daemon, &run.session);
    }
}

fn is_the_newest(daemon: &Daemon, run: &TaskRun) -> bool {
    let newest = daemon.runs().get(&run.session);
    newest.is_some_and(|newest| newest.task == run.task)
}

fn goes_from(daemon: &Daemon, session: &SessionId, part: CoachPart) -> bool {
    let changed = daemon.change_run(session, |run| {
        let coach = run.learning.coach.as_mut();
        coach
            .filter(|coach| coach.part == part)
            .map(|coach| coach.part = CoachPart::Rests)
    });
    changed.flatten().is_some()
}

pub fn coach_of(daemon: &Daemon, arm: &ArmId) -> Option<(TaskRun, Coach)> {
    let session = daemon.runs().session_coached_by(arm)?;
    let run = daemon.runs().get(&session)?;
    let coach = run.learning.coach.clone()?;
    Some((run, coach))
}

pub fn ask(
    daemon: &Daemon,
    arm: &ArmId,
    question: String,
    choices: Vec<String>,
    ability: Ability,
) -> Result<(), String> {
    let (run, _) = coach_of(daemon, arm).ok_or(NOT_ASKED_NOW)?;
    let answer_with = AnswerWith::Choice { choices };
    guess::open(daemon, &run.session, question, answer_with).map_err(|error| error.message)?;
    daemon.change_run(&run.session, |run| {
        if let Some(coach) = &mut run.learning.coach {
            coach.part = CoachPart::Rests;
            coach.ability = ability;
        }
    });
    Ok(())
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
        CoachPart::Judges => gave_no_verdict(daemon, &run.session),
        CoachPart::Rests => {}
    }
    true
}

pub async fn judges(daemon: &Arc<Daemon>, run: &TaskRun, guess: &Guess) {
    let coach = daemon.change_run(&run.session, |run| {
        let coach = run.learning.coach.as_mut()?;
        coach.part = CoachPart::Judges;
        Some(coach.clone())
    });
    let Some(coach) = coach.flatten() else {
        return starts_to_judge(daemon, run, guess).await;
    };
    let diffs = changes::diffs(daemon, run).await;
    let works_in = run.places.first().map(|(repo, _)| repo);
    let files = changes::names_for(daemon, &diffs, &coach.arm, works_in);
    let text = coach_prompt::judge(guess, &files, &[]);
    let in_full = prompt::for_a_new_agent_session(&coach.prompt, &text);
    comeback_methods::bring_back(daemon, &coach.arm).await;
    if let Err(error) = arms::submit_takos(daemon, &coach.arm, text, in_full) {
        tracing::warn!(error = error.message, "the Coach can't check a guess");
        return gave_no_verdict(daemon, &run.session);
    }
    stops_waiting_for_a_verdict(daemon, run).await;
}

async fn stops_waiting_for_a_verdict(daemon: &Arc<Daemon>, run: &TaskRun) {
    tokio::time::sleep(daemon.config().coach.for_a_verdict).await;
    if is_the_newest(daemon, run) {
        gave_no_verdict(daemon, &run.session);
    }
}

async fn starts_to_judge(daemon: &Arc<Daemon>, run: &TaskRun, guess: &Guess) {
    let evidence = compare::evidence_of(daemon, run);
    let is_unproven =
        run.learning.looks_for_a_cause() && !evidence.iter().any(Evidence::is_the_cause);
    let after = run.stage_after_the_result(COMPARE);
    let (false, true, Some(after)) = (is_unproven, run.learning.question.is_some(), after) else {
        return compare::show_unchecked(daemon, run, guess).await;
    };
    let diffs = changes::diffs(daemon, run).await;
    let text = coach_prompt::judge(guess, &[], &evidence::that_counts(&evidence));
    let started = |arm: &ArmId, prompt: &str| {
        let coach = Coach {
            arm: arm.clone(),
            prompt: prompt.to_string(),
            part: CoachPart::Judges,
            ability: run.learning.ability(),
        };
        daemon.change_run(&run.session, |run| run.learning.coach = Some(coach));
    };
    let start = runner::start_beside_the_loop(daemon, run, COACH, after, &text, &diffs, started);
    if let Err(error) = start.await {
        tracing::warn!(
            error = error.message,
            "the Coach can't start to check a guess"
        );
        goes_from(daemon, &run.session, CoachPart::Judges);
        return compare::show_unchecked(daemon, run, guess).await;
    }
    stops_waiting_for_a_verdict(daemon, run).await;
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

pub async fn judge(daemon: &Arc<Daemon>, arm: &ArmId, verdict: Verdict) -> Result<(), String> {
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
    Ok(())
}
