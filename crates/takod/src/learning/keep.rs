use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tako_protocol::arm::ArmId;
use tako_protocol::explain::ExplainState;
use tako_protocol::guess::GuessState;
use tako_protocol::learner::{Ability, Area, LearnerAreaResult};
use tako_protocol::learning_session::YouSaid;
use tako_protocol::loop_file::LoopEntry;
use tako_protocol::task::{Compare, CompareOutcome, Confidence, Task};
use tako_protocol::types::SessionId;
use time::OffsetDateTime;

use super::keep_prompt;
use super::side_arm::Told;
use crate::attach_methods::arm_record;
use crate::daemon::Daemon;
use crate::learner::KNOWN_FROM;
use crate::learning_session::{self, AnsweredFirst};
use crate::loops::record::{RunArmState, TaskRun};
use crate::loops::run::RunState;
use crate::loops::{changes, runner};
use crate::practice::{Drills, FixedError, MadeFrom};
use crate::tasks;

pub const SCRIBE: &str = "scribe";
const KEEP: &str = "keep";
const WHOLE_REPO: &str = "";
const NOT_ON_THE_LIST: &str =
    "about is the number of a line under What may become an item. Each line can become one item.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scribe {
    pub arm: ArmId,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub works: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MayBecomeAnItem {
    pub from: MadeFrom,
    pub what_happened: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<FixedError>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_told: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_an_item: bool,
}

impl MayBecomeAnItem {
    pub fn new(from: MadeFrom, what_happened: String) -> MayBecomeAnItem {
        MayBecomeAnItem {
            from,
            what_happened,
            fixed: None,
            is_told: false,
            is_an_item: false,
        }
    }

    fn of(compare: &Compare) -> Option<MayBecomeAnItem> {
        let from = made_from(compare.outcome(), compare.confidence)?;
        Some(MayBecomeAnItem::new(from, keep_prompt::compared(compare)))
    }
}

fn from_a_pretest(answer: AnsweredFirst) -> Option<MayBecomeAnItem> {
    let outcome = match answer.you {
        YouSaid::Right => CompareOutcome::Right,
        YouSaid::Wrong => CompareOutcome::Surprise,
        YouSaid::DontKnow => CompareOutcome::Gap,
    };
    let from = made_from(outcome, answer.confidence)?;
    let what = keep_prompt::answered_first(&answer);
    Some(MayBecomeAnItem::new(from, what))
}

fn made_from(outcome: CompareOutcome, confidence: Option<Confidence>) -> Option<MadeFrom> {
    let is_a_guess = confidence.is_none_or(|sure| sure == Confidence::Guessing);
    match outcome {
        CompareOutcome::Surprise if is_a_guess => Some(MadeFrom::New),
        CompareOutcome::Surprise => Some(MadeFrom::Surprise),
        CompareOutcome::Right if is_a_guess => Some(MadeFrom::LuckyGuess),
        CompareOutcome::Close => Some(MadeFrom::Missed),
        CompareOutcome::Gap => Some(MadeFrom::New),
        CompareOutcome::Right | CompareOutcome::NotChecked => None,
    }
}

pub fn scribe_of(daemon: &Daemon, arm: &ArmId) -> Option<TaskRun> {
    let is_the_scribe = |run: &TaskRun| {
        let scribe = run.learning.scribe.as_ref();
        scribe.is_some_and(|scribe| scribe.arm == *arm)
    };
    let session = daemon.runs().session_where(is_the_scribe)?;
    daemon.runs().get(&session)
}

pub async fn starts_when_it_is_time(daemon: &Arc<Daemon>, session: &SessionId) {
    let Some(run) = daemon.runs().get(session) else {
        return;
    };
    let task = daemon.task(session).filter(|task| task.task == run.task);
    if !task.is_some_and(|task| has_answered(&task)) || !keeps_something(&run) {
        return;
    }
    let compare = daemon
        .task(session)
        .and_then(|mut task| task.compares.pop());
    let is_first = daemon.change_run(session, |run| {
        let is_first = !std::mem::replace(&mut run.learning.has_kept, true);
        if is_first {
            let new = compare.as_ref().and_then(MayBecomeAnItem::of);
            run.learning.may_become.extend(new);
            let of_the_pretest = learning_session::pretest_answers(run);
            let of_the_pretest = of_the_pretest.into_iter().filter_map(from_a_pretest);
            run.learning.may_become.extend(of_the_pretest);
        }
        is_first
    });
    if is_first != Some(true) {
        return;
    }
    starts(daemon, session).await;
    tells_what_is_new(daemon, session).await;
}

fn has_answered(task: &Task) -> bool {
    match task.guess.as_ref().map(|guess| &guess.state) {
        None | Some(GuessState::Peeked) => true,
        Some(GuessState::Coming | GuessState::Open) => false,
        Some(GuessState::Guessed { .. } | GuessState::Gap) => !task.compares.is_empty(),
    }
}

fn keeps_something(run: &TaskRun) -> bool {
    run.run.state == RunState::Done && can_still_make_an_item(run)
}

pub fn can_still_make_an_item(run: &TaskRun) -> bool {
    let has_the_stage = run.run.entries.iter().any(|entry| match entry {
        LoopEntry::Stage(stage) => stage.name == KEEP && stage.arms.is_empty(),
        LoopEntry::PlanGate | LoopEntry::CheckGate { .. } => false,
    });
    has_the_stage && !run.learning.has_kept && most_items(run) > 0
}

fn most_items(run: &TaskRun) -> usize {
    run.learning.dose(&run.for_task.found).most_items()
}

async fn starts(daemon: &Arc<Daemon>, session: &SessionId) {
    let Some(run) = daemon.runs().get(session) else {
        return;
    };
    let known = what_you_know(daemon, &run).await;
    let run = with_a_fixed_error(daemon, run, known.as_ref());
    let diffs = if run.learns.is_some() {
        Vec::new()
    } else {
        changes::diffs(daemon, &run).await
    };
    if diffs.is_empty() && run.learning.may_become.is_empty() {
        return;
    }
    let weakest = known.map_or(Ability::Understanding, |known| known.weakest);
    let drills = Drills::of(daemon);
    let tags = match &run.learns {
        Some(own) => keep_prompt::Tags::Topic(&own.topic),
        None => keep_prompt::Tags::ChangedFiles,
    };
    let may_become = &run.learning.may_become;
    let text = keep_prompt::keep(may_become, most_items(&run), weakest, drills, tags);
    let told = run.learning.may_become.len();
    let started = |arm: &ArmId, prompt: &str| {
        let scribe = Scribe {
            arm: arm.clone(),
            prompt: prompt.to_string(),
            works: true,
        };
        daemon.change_run(session, |run| {
            run.learning.scribe = Some(scribe);
            let listed = run.learning.may_become.iter_mut().take(told);
            listed.for_each(|own| own.is_told = true);
        });
    };
    let start =
        runner::start_beside_the_loop(daemon, &run, SCRIBE, KEEP, &text, &diffs, started).await;
    if let Err(error) = start {
        tracing::warn!(error = error.message, %session, "the Scribe can't start");
        if !runner::is_turned_off(daemon, &run, SCRIBE).await {
            rests(daemon, session, true);
        }
    }
}

pub fn ended(daemon: &Daemon, arm: &ArmId, how: RunArmState) -> bool {
    let Some(run) = scribe_of(daemon, arm) else {
        return false;
    };
    let ran_fine = how == RunArmState::Done;
    if ran_fine && daemon.arms().has_a_prompt(arm) {
        return true;
    }
    let worked = run.learning.scribe.is_some_and(|scribe| scribe.works);
    rests(daemon, &run.session, worked && !ran_fine);
    true
}

pub fn stopped_by_a_restart(daemon: &Daemon, session: &SessionId) {
    let scribe = daemon
        .runs()
        .get(session)
        .and_then(|run| run.learning.scribe);
    let Some(scribe) = scribe.filter(|scribe| scribe.works) else {
        return;
    };
    let goes_on = arm_record(daemon, &scribe.arm).is_ok_and(|(_, record)| !record.queue.is_empty());
    if !goes_on {
        rests(daemon, session, true);
    }
}

fn rests(daemon: &Daemon, session: &SessionId, has_failed: bool) {
    let failed_in_this_task = daemon.change_run(session, |run| {
        if let Some(scribe) = &mut run.learning.scribe {
            scribe.works = false;
        }
        run.learning.scribe_failed |= has_failed;
        run.learning.scribe_failed
    });
    if failed_in_this_task == Some(true) {
        tasks::show_run(daemon, session);
    }
}

async fn what_you_know(daemon: &Arc<Daemon>, run: &TaskRun) -> Option<LearnerAreaResult> {
    let (repo, _) = run.places.first()?;
    let path = run.for_task.found.area.clone();
    let area = Area::Code {
        repo: repo.clone(),
        path: path.unwrap_or_else(|| WHOLE_REPO.to_string()),
    };
    let daemon = Arc::clone(daemon);
    let now = OffsetDateTime::now_utc();
    let known = tokio::task::spawn_blocking(move || daemon.learner().area(&area, now));
    known.await.ok()
}

fn with_a_fixed_error(daemon: &Daemon, run: TaskRun, known: Option<&LearnerAreaResult>) -> TaskRun {
    let is_learning = known.is_none_or(|known| known.level < KNOWN_FROM);
    let has_room = run.learning.may_become.len() < most_items(&run);
    if !is_learning || !has_room {
        return run;
    }
    let Some(fixed) = run.learning.fixed.clone() else {
        return run;
    };
    let new = MayBecomeAnItem {
        fixed: Some(fixed.clone()),
        ..MayBecomeAnItem::new(MadeFrom::FixedError, keep_prompt::fixed(&fixed))
    };
    let changed = daemon.change_run(&run.session, |run| {
        run.learning.may_become.push(new);
        run.clone()
    });
    changed.unwrap_or(run)
}

pub fn fixed_error(run: &TaskRun, about: usize) -> Option<FixedError> {
    let listed = run.learning.may_become.get(about.checked_sub(1)?)?;
    listed.fixed.clone()
}

pub fn also_happened(daemon: &Arc<Daemon>, run: &TaskRun, new: MayBecomeAnItem) {
    let is_added = daemon.change_run(&run.session, |newest| {
        let is_the_same = newest.task == run.task;
        if is_the_same {
            newest.learning.may_become.push(new);
        }
        is_the_same
    });
    if is_added == Some(true) {
        let (daemon, session) = (Arc::clone(daemon), run.session.clone());
        tokio::spawn(async move { tells_what_is_new(&daemon, &session).await });
    }
}

async fn tells_what_is_new(daemon: &Arc<Daemon>, session: &SessionId) {
    let new = daemon.change_run(session, |run| {
        let scribe = run.learning.scribe.clone()?;
        let has_room = run.learning.items_made < most_items(run);
        let listed = &mut run.learning.may_become;
        let is_new = has_room && listed.iter().any(|own| !own.is_told);
        listed.iter_mut().for_each(|own| own.is_told = true);
        is_new.then_some(scribe)
    });
    let (Some(Some(scribe)), Some(run)) = (new, daemon.runs().get(session)) else {
        return;
    };
    let left = most_items(&run).saturating_sub(run.learning.items_made);
    let told = Told {
        arm: &scribe.arm,
        first_prompt: &scribe.prompt,
    };
    let text = |_: &[String]| keep_prompt::one_more(&run.learning.may_become, left);
    let works_again = || {
        daemon.change_run(session, |run| {
            if let Some(scribe) = &mut run.learning.scribe {
                scribe.works = true;
            }
        });
    };
    if let Err(error) = told.hears(daemon, &run, &[], text, works_again).await {
        tracing::warn!(error = error.message, %session, "can't tell the Scribe more");
        rests(daemon, session, true);
    }
}

pub fn takes_a_place(
    daemon: &Daemon,
    session: &SessionId,
    about: usize,
) -> Result<MadeFrom, String> {
    let taken = daemon.change_run(session, |run| {
        let most = most_items(run);
        if run.learning.items_made >= most {
            return Err(format!("This task has its {most} items. End your turn."));
        }
        let at = about.checked_sub(1).ok_or(NOT_ON_THE_LIST)?;
        let listed = run.learning.may_become.get_mut(at);
        let own = listed.filter(|own| own.is_told && !own.is_an_item);
        let own = own.ok_or(NOT_ON_THE_LIST)?;
        own.is_an_item = true;
        run.learning.items_made += 1;
        Ok(own.from)
    });
    taken.ok_or(NOT_ON_THE_LIST)?
}

pub fn gives_the_place_back(daemon: &Daemon, session: &SessionId, about: usize) {
    daemon.change_run(session, |run| {
        let listed = about
            .checked_sub(1)
            .and_then(|at| run.learning.may_become.get_mut(at));
        if let Some(own) = listed.filter(|own| own.is_an_item) {
            own.is_an_item = false;
            run.learning.items_made = run.learning.items_made.saturating_sub(1);
        }
    });
}

pub fn didnt_explain(daemon: &Arc<Daemon>, run: &TaskRun, question: &str, before: &ExplainState) {
    let (from, what) = match before {
        ExplainState::OneGap { text, gap, .. } => (
            MadeFrom::Missed,
            keep_prompt::has_a_gap(question, text, gap),
        ),
        ExplainState::Open if run.learns.is_some() => {
            (MadeFrom::New, keep_prompt::skipped_the_idea(question))
        }
        ExplainState::Open => (MadeFrom::New, keep_prompt::skipped(question)),
        _ => return,
    };
    also_happened(daemon, run, MayBecomeAnItem::new(from, what));
}

pub fn wrote_a_note(daemon: &Arc<Daemon>, run: &TaskRun, line: &str) {
    let what = if run.learns.is_some() {
        keep_prompt::is_unclear(line)
    } else {
        keep_prompt::noted(line)
    };
    also_happened(daemon, run, MayBecomeAnItem::new(MadeFrom::YourNote, what));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn your_confidence_decides_what_becomes_an_item() {
        use CompareOutcome::{Close, Gap, NotChecked, Right, Surprise};
        use Confidence::{Certain, FairlySure, Guessing};
        let table = [
            (Surprise, Some(Certain), Some(MadeFrom::Surprise)),
            (Surprise, Some(FairlySure), Some(MadeFrom::Surprise)),
            (Surprise, Some(Guessing), Some(MadeFrom::New)),
            (Right, Some(Guessing), Some(MadeFrom::LuckyGuess)),
            (Right, Some(FairlySure), None),
            (Right, Some(Certain), None),
            (Close, Some(Certain), Some(MadeFrom::Missed)),
            (Close, Some(Guessing), Some(MadeFrom::Missed)),
            (Gap, None, Some(MadeFrom::New)),
            (NotChecked, Some(Certain), None),
        ];
        for (outcome, confidence, expected) in table {
            let found = made_from(outcome, confidence);
            assert_eq!(found, expected, "{outcome:?} {confidence:?}");
        }
    }
}
