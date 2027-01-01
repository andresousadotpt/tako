use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::blank::{
    Blank, BlankCheck, BlankReply, BlankState, Versions, lines_of_your_part,
};
use tako_protocol::learner::{Ability, HowSkipped, Question, SkillDial};
use tako_protocol::learning_session::Form;

use super::learning_run::record;
use super::{form, trace};
use crate::daemon::Daemon;
use crate::learner::events::{Answer, Outcome, What};
use crate::learning::{self, NOT_OPEN};
use crate::loops::record::{RunArm, TaskRun};
use crate::loops::run::RunState;
use crate::loops::runner;
use crate::tasks;

const GIVE_YOUR_OWN: &str =
    "Give your own version of the part in `own`. The user sees it after they wrote theirs.";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct YourPart {
    #[serde(default)]
    pub stands: Stands,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writers_version: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub was_refused: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub was_wrong: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub counts_already: bool,
    #[serde(default)]
    pub times_checked: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_yours: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stands {
    #[default]
    ToWrite,
    Written,
    ThereIsNone,
    Over,
}

impl YourPart {
    fn counts(&mut self, is_right: bool) -> Option<Outcome> {
        if self.counts_already {
            return None;
        }
        if !is_right {
            self.was_wrong = true;
            return None;
        }
        self.counts_already = true;
        Some(if self.was_wrong {
            Outcome::Close
        } else {
            Outcome::Right
        })
    }

    fn ends(&mut self) -> Option<Outcome> {
        self.stands = Stands::Over;
        let counts = self.was_wrong && !self.counts_already;
        self.counts_already |= counts;
        counts.then_some(Outcome::Wrong)
    }
}

pub fn form_for(run: &TaskRun, may_edit: bool) -> Option<Form> {
    form::of(run).filter(|_| may_edit)
}

pub fn size_for(daemon: &Daemon, run: &TaskRun, may_edit: bool) -> SkillDial {
    let (Some(form), Some(own)) = (form_for(run, may_edit), &run.learns) else {
        return SkillDial::None;
    };
    form::size(form, daemon.learner().size_for(&own.topic))
}

pub fn there_is_none(run: &mut TaskRun) -> bool {
    let stage = run.run.stage().map(|stage| stage.name.clone());
    let writes = stage.is_some_and(|stage| run.arms_of(&stage).any(|arm| arm.may_edit));
    let is_left = run.learning.a_part_is_yours;
    let Some(own) = run.learns.as_mut().filter(|_| writes && !is_left) else {
        return false;
    };
    let is_new = own.your_part.stands == Stands::ToWrite;
    if is_new {
        own.your_part.stands = Stands::ThereIsNone;
    }
    is_new
}

pub fn says_there_is_none(run: &TaskRun) -> bool {
    stands(run) == Some(Stands::ThereIsNone)
}

fn stands(run: &TaskRun) -> Option<Stands> {
    Some(run.learns.as_ref()?.your_part.stands)
}

pub fn hides_the_writer(run: &TaskRun, arm: &RunArm) -> bool {
    let is_going = matches!(
        run.run.state,
        RunState::Running | RunState::WaitsForYourPart
    );
    is_going
        && form_for(run, arm.may_edit) == Some(Form::TryFirst)
        && stands(run) == Some(Stands::ToWrite)
}

pub fn keeps_its_version(run: &TaskRun, arm: &ArmId) -> bool {
    run.arm(arm).is_some_and(|arm| hides_the_writer(run, arm))
}

pub fn hidden_arms(run: &TaskRun) -> Vec<ArmId> {
    let guess_comes_first = super::pretest::comes_first(run);
    run.arms
        .iter()
        .filter(|arm| {
            guess_comes_first || hides_the_writer(run, arm) || trace::keeps_the_path(run, arm)
        })
        .map(|arm| arm.arm.clone())
        .collect()
}

pub fn has_its_own_version(
    run: &TaskRun,
    arm: &RunArm,
    own: Option<String>,
) -> Result<Option<String>, String> {
    let tries_first = form_for(run, arm.may_edit) == Some(Form::TryFirst);
    match own {
        None if tries_first => Err(GIVE_YOUR_OWN.to_string()),
        own => Ok(own.filter(|_| tries_first)),
    }
}

pub fn is_left(run: &mut TaskRun, writers_version: Option<String>) {
    if let Some(own) = &mut run.learns {
        own.your_part.writers_version = writers_version;
    }
}

pub fn is_refused_once(daemon: &Daemon, run: &TaskRun) -> bool {
    let is_first = daemon.change_run(&run.session, |run| {
        let own = run.learns.as_mut()?;
        Some(!std::mem::replace(&mut own.your_part.was_refused, true))
    });
    is_first.flatten() == Some(true)
}

pub async fn answer(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
    reply: BlankReply,
) -> Result<(), RpcError> {
    match reply {
        BlankReply::Done => is_done(daemon, run),
        BlankReply::HandBack => is_handed_back(daemon, run).await,
        BlankReply::ChangeIt => {
            change(daemon, run, |blank| match blank.state {
                BlankState::Done { check: Some(_) } | BlankState::NotChecked => {
                    blank.versions = None;
                    Ok(BlankState::Open)
                }
                _ => Err(closed()),
            })?;
            Ok(())
        }
        BlankReply::CheckAgain => {
            let blank = change(daemon, run, |blank| match blank.state {
                BlankState::NotChecked => Ok(BlankState::Done { check: None }),
                _ => Err(closed()),
            })?;
            is_to_be_checked(daemon, run, blank);
            Ok(())
        }
        BlankReply::GoOn => goes_on(daemon, run).await,
    }
}

fn is_done(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<(), RpcError> {
    let blank = change(daemon, run, |blank| {
        if !blank.is_open() {
            return Err(closed());
        }
        learning::is_changed(run, blank)?;
        blank.state = BlankState::Done { check: None };
        blank.versions = versions(run, blank);
        Ok(blank.state.clone())
    })?;
    is_to_be_checked(daemon, run, blank);
    Ok(())
}

fn is_to_be_checked(daemon: &Arc<Daemon>, run: &TaskRun, blank: Blank) {
    let newer = daemon.change_run(&run.session, |run| {
        let own = run.learns.as_mut()?;
        own.your_part.stands = Stands::Written;
        own.your_part.times_checked += 1;
        own.your_part.is_yours = true;
        Some(run.clone())
    });
    if let Some(run) = newer.flatten() {
        tokio::spawn(learning::coach_checks(Arc::clone(daemon), run, blank));
    }
}

async fn is_handed_back(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<(), RpcError> {
    let has_a_version = run
        .learns
        .as_ref()
        .is_some_and(|own| own.your_part.writers_version.is_some());
    if !has_a_version {
        learning::goes_back_to_the_writer(daemon, run).await?;
    }
    if has_a_version {
        change(daemon, run, |blank| {
            if !blank.is_open() {
                return Err(closed());
            }
            blank.state = BlankState::HandedBack;
            blank.versions = versions(run, blank);
            Ok(blank.state.clone())
        })?;
    }
    let is_new = daemon.change_run(&run.session, |run| {
        let own = &mut run.learns.as_mut()?.your_part;
        own.stands = if has_a_version {
            Stands::Written
        } else {
            Stands::Over
        };
        Some(!std::mem::replace(&mut own.counts_already, true))
    });
    if is_new.flatten() == Some(true) {
        let skipped = What::Skipped {
            question: Question::Blank,
            debt: None,
            how: Some(HowSkipped::HandedBack),
            seconds: None,
        };
        record(daemon, run, skipped);
    }
    Ok(())
}

async fn goes_on(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<(), RpcError> {
    let blank = daemon.task(&run.session).and_then(|task| task.blank);
    let is_checking = blank.is_some_and(|blank| blank.state == BlankState::Done { check: None });
    let ended = daemon.change_run(&run.session, |run| {
        let own = &mut run.learns.as_mut()?.your_part;
        let can_go_on = matches!(own.stands, Stands::Written | Stands::ThereIsNone);
        (can_go_on && !is_checking).then(|| own.ends())
    });
    if let Some(outcome) = ended.flatten().ok_or_else(closed)? {
        counts(daemon, run, outcome);
    }
    runner::goes_on_after_your_part(daemon, run).await
}

pub fn is_checked(daemon: &Arc<Daemon>, run: &TaskRun, check: &BlankCheck) {
    let outcome = daemon.change_run(&run.session, |run| {
        let own = run.learns.as_mut()?;
        own.your_part.counts(check.is_right)
    });
    if let Some(outcome) = outcome.flatten() {
        counts(daemon, run, outcome);
    }
}

fn counts(daemon: &Arc<Daemon>, run: &TaskRun, outcome: Outcome) {
    let answer = Answer {
        question: Question::Blank,
        ability: Ability::Understanding,
        outcome,
        confidence: None,
        seconds: 0,
    };
    record(daemon, run, What::Answered(answer));
}

pub fn isnt_checked(daemon: &Daemon, asked_in: &TaskRun) -> bool {
    let times = |run: &TaskRun| Some(run.learns.as_ref()?.your_part.times_checked);
    let newest = daemon.runs().get(&asked_in.session);
    let is_the_same_check = newest
        .is_some_and(|newest| newest.task == asked_in.task && times(&newest) == times(asked_in));
    if asked_in.learns.is_none() || !is_the_same_check {
        return is_the_same_check;
    }
    change(daemon, asked_in, |blank| match blank.state {
        BlankState::Done { check: None } => Ok(BlankState::NotChecked),
        _ => Err(closed()),
    })
    .ok();
    true
}

fn change(
    daemon: &Daemon,
    run: &TaskRun,
    to: impl FnOnce(&mut Blank) -> Result<BlankState, RpcError>,
) -> Result<Blank, RpcError> {
    tasks::change_blank(daemon, &run.session, &run.task, |blank| {
        let blank = blank.as_mut().ok_or_else(closed)?;
        blank.state = to(blank)?;
        Ok(blank.clone())
    })
}

fn closed() -> RpcError {
    RpcError::invalid_request(NOT_OPEN)
}

pub fn stays_out_of_pull_requests(daemon: &Daemon, run: &TaskRun) {
    let places = run.places.iter().filter_map(|(_, place)| place.worktree());
    let own: Vec<PathBuf> = places.map(|own| own.worktree.clone()).collect();
    let is_an_exercise = run.learns.is_some();
    daemon.pull_requests().change(&run.session, |saved| {
        saved.exercises.retain(|one| !own.contains(one));
        if is_an_exercise {
            saved.exercises.extend(own);
        }
    });
}

fn versions(run: &TaskRun, blank: &Blank) -> Option<Versions> {
    let own = run.learns.as_ref()?;
    let writers = own.your_part.writers_version.clone()?;
    let your_file = || {
        let folder = run.place_in(&blank.repo)?.folder();
        std::fs::read_to_string(folder.join(&blank.path)).ok()
    };
    let yours = match blank.state {
        BlankState::HandedBack => None,
        _ => your_file().and_then(|text| part_in(&text, blank)),
    };
    Some(Versions { yours, writers })
}

fn part_in(text: &str, blank: &Blank) -> Option<String> {
    let lines = text.lines().enumerate();
    let part = lines_of_your_part(blank, lines.map(|(at, line)| (at + 1, line)))?;
    let before = part.start() - 1;
    let yours = text.lines().skip(before).take(part.end() - before);
    Some(yours.collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_counts_once() {
        let mut right = YourPart::default();
        assert_eq!(right.counts(true), Some(Outcome::Right));
        assert_eq!(right.counts(false), None);
        assert_eq!(right.ends(), None);

        let mut changed = YourPart::default();
        assert_eq!(changed.counts(false), None);
        assert_eq!(changed.counts(true), Some(Outcome::Close));
        assert_eq!(changed.ends(), None);

        let mut stays_wrong = YourPart::default();
        assert_eq!(stays_wrong.counts(false), None);
        assert_eq!(stays_wrong.ends(), Some(Outcome::Wrong));

        assert_eq!(YourPart::default().ends(), None);
    }
}
