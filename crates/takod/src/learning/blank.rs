use std::fs;
use std::path::{Component, Path};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::blank::{
    Blank, BlankCheck, BlankReply, BlankState, TaskBlankParams, lines_of_your_part,
};
use tako_protocol::learner::{Ability, HowSkipped, Question, SkillDial};
use tako_protocol::storage::RepoId;
use tako_protocol::task::Author;
use tako_protocol::types::Empty;
use time::OffsetDateTime;

use super::coach::{self, CoachPart};
use super::coach_prompt;
use super::explain::{Checked, line_of_code};
use super::friction::{self, Form};
use crate::daemon::Daemon;
use crate::learner::debt_of;
use crate::learner::events::{Answer, Event, Outcome, What};
use crate::loops::record::{RunArm, TaskRun};
use crate::loops::{changes, runner};
use crate::params::field;
use crate::{learner, learning_session, tasks};

pub const NOT_OPEN: &str = "This part isn't yours to write now.";
const NOT_CHANGED: &str = "You didn't change this part yet. Write it and save the file.";
const ONE_IS_ENOUGH: &str = "The user got one part of this task already. Write this one yourself.";
const NOT_ASKED_NOW: &str = "tako doesn't wait for this now. End your turn.";
const NAME_THE_LINE: &str = "The user writes only one line this time. Name it in only_line.";
const THE_WHOLE_PART: &str = "The user writes the whole part. Leave out only_line.";
const STUB_CONTEXT: &str = "tako 2026-12-28 the file of a blank";

#[derive(Debug)]
pub struct Left {
    pub path: String,
    pub line: u32,
    pub name: String,
    pub decide: String,
    pub only_line: Option<u32>,
    pub own: Option<String>,
}

pub fn size_for_you(daemon: &Daemon, run: &TaskRun, repo: &RepoId, may_edit: bool) -> SkillDial {
    if run.learns.is_some() {
        return learning_session::size_for(daemon, run, may_edit);
    }
    if form_for(daemon, run) == Form::NotThisTime {
        return SkillDial::None;
    }
    size_by_area(daemon, run, repo, may_edit)
}

fn size_by_area(daemon: &Daemon, run: &TaskRun, repo: &RepoId, may_edit: bool) -> SkillDial {
    if !may_edit || !run.learning.leaves_a_part() {
        return SkillDial::None;
    }
    let area = run.for_task.found.area.as_deref();
    let now = OffsetDateTime::now_utc();
    daemon.learner().smallest_part(repo, area, now)
}

fn form_for(daemon: &Daemon, run: &TaskRun) -> Form {
    if run.learns.is_some() {
        Form::Usual
    } else {
        friction::of_the_next(daemon, run, Question::Blank)
    }
}

pub fn leaves_only_a_line(daemon: &Daemon, run: &TaskRun) -> bool {
    form_for(daemon, run) == Form::Easier
}

pub fn saves_that_no_part_was_left(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
    repo: &RepoId,
    may_edit: bool,
) {
    let fits = size_by_area(daemon, run, repo, may_edit) != SkillDial::None;
    if run.learns.is_some() || !fits || form_for(daemon, run) != Form::NotThisTime {
        return;
    }
    let is_first = daemon.change_run(&run.session, |run| {
        !std::mem::replace(&mut run.learning.your_part_is_left_out, true)
    });
    if is_first != Some(true) {
        return;
    }
    let question = Question::Blank;
    let event =
        Event::now(What::NotAsked { question }).in_task(&run.session, Some(run.task.clone()));
    if let Err(error) = learner::record(daemon, Some(repo), event) {
        tracing::warn!(%error, "can't save that the Writer left no part");
    }
}

pub fn part_for_you(
    daemon: &Daemon,
    run: &TaskRun,
    repo: &RepoId,
    may_edit: bool,
) -> Option<&'static str> {
    match size_for_you(daemon, run, repo, may_edit) {
        SkillDial::None => None,
        _ if leaves_only_a_line(daemon, run) => {
            Some("one line inside a function that you write, like the condition that decides")
        }
        SkillDial::Small => Some("one function or one test"),
        SkillDial::Medium => Some("two or three functions, or a test file"),
        SkillDial::Large if run.learns.is_some() => Some("the whole part, except its tests"),
        SkillDial::Large => Some("one whole step of the plan, except its tests"),
    }
}

pub fn may_leave_a_part(daemon: &Daemon, run: &TaskRun, arm: &RunArm) -> bool {
    size_for_you(daemon, run, &arm.repo, arm.may_edit) != SkillDial::None
}

pub fn leave(daemon: &Arc<Daemon>, run: &TaskRun, arm: &RunArm, left: Left) -> Result<(), String> {
    match (leaves_only_a_line(daemon, run), left.only_line) {
        (true, None) => return Err(NAME_THE_LINE.to_string()),
        (false, Some(_)) => return Err(THE_WHOLE_PART.to_string()),
        _ => {}
    }
    let writers_version = learning_session::has_its_own_version(run, arm, left.own)?;
    let stub = file_as_it_is(run, &arm.repo, &left.path)
        .ok_or_else(|| format!("This repo has no file {}.", left.path))?;
    let blank = Blank {
        by: Author {
            name: arm.shown_name.clone(),
            arm: arm.arm.clone(),
        },
        repo: arm.repo.clone(),
        path: left.path,
        line: left.line,
        name: left.name,
        decide: left.decide,
        only_line: left.only_line,
        state: BlankState::New,
        versions: None,
    };
    let is_there = changes::line_of(daemon, run, &blank.repo, &blank.path, blank.line)
        .is_some_and(|line| line.contains(blank.identifier()));
    if blank.identifier().is_empty() || !is_there {
        let Blank { path, line, .. } = &blank;
        let name = &blank.name;
        return Err(format!("Line {line} of {path} doesn't have {name}."));
    }
    if let Some(line) = blank.only_line
        && !is_inside(daemon, run, &blank, line)
    {
        return Err(format!("Line {line} isn't inside {}.", blank.name));
    }
    let new = blank.clone();
    let left = tasks::change_blank(daemon, &run.session, &run.task, |own| {
        if own.as_ref().is_some_and(|own| !may_be_replaced(run, own)) {
            return Err(RpcError::invalid_request(ONE_IS_ENOUGH));
        }
        *own = Some(new);
        Ok(())
    });
    left.map_err(|error| error.message)?;
    daemon.change_run(&run.session, |run| {
        run.learning.stub = Some(stub);
        run.learning.a_part_is_yours = true;
        learning_session::your_part_is_left(run, writers_version);
    });
    tokio::spawn(coach_reads(Arc::clone(daemon), run.clone(), blank));
    Ok(())
}

fn is_inside(daemon: &Daemon, run: &TaskRun, blank: &Blank, line: u32) -> bool {
    let Some(text) = changes::text_of(daemon, run, &blank.repo, &blank.path) else {
        return false;
    };
    let lines = text.lines().enumerate().map(|(at, line)| (at + 1, line));
    let line = line as usize;
    lines_of_your_part(blank, lines)
        .is_some_and(|function| function.contains(&line) && line != *function.start())
}

fn may_be_replaced(run: &TaskRun, blank: &Blank) -> bool {
    run.learns.is_some() && blank.state == BlankState::Refused
}

async fn coach_reads(daemon: Arc<Daemon>, run: TaskRun, blank: Blank) {
    let prompt = |diffs: &[String]| coach_prompt::read_the_blank(&blank, diffs);
    let part = CoachPart::ReadsTheBlank;
    let tells = async {
        if let Err(error) = coach::tell(&daemon, &run, part, Ability::Understanding, prompt).await {
            tracing::warn!(error = error.message, "the Coach can't read a blank");
            opens(&daemon, &run);
        }
    };
    let gives_up = async {
        tokio::time::sleep(daemon.config().coach.for_a_question).await;
        opens(&daemon, &run);
    };
    tokio::join!(tells, gives_up);
}

pub fn opens(daemon: &Daemon, run: &TaskRun) {
    if goes_from_new_to(daemon, run, BlankState::Open).is_some() {
        coach::goes_from(daemon, &run.session, CoachPart::ReadsTheBlank);
    }
}

fn goes_from_new_to(daemon: &Daemon, run: &TaskRun, state: BlankState) -> Option<Blank> {
    let changed = tasks::change_blank(daemon, &run.session, &run.task, |blank| {
        let blank = in_state(blank, |state| *state == BlankState::New)?;
        blank.state = state;
        Ok(blank.clone())
    });
    changed.ok()
}

fn in_state(
    blank: &mut Option<Blank>,
    is_right: impl Fn(&BlankState) -> bool,
) -> Result<&mut Blank, RpcError> {
    blank
        .as_mut()
        .filter(|blank| is_right(&blank.state))
        .ok_or_else(|| RpcError::invalid_request(NOT_OPEN))
}

pub fn is_read(daemon: &Arc<Daemon>, run: &TaskRun, checked: &Checked) -> Result<(), String> {
    coach::goes_from(daemon, &run.session, CoachPart::ReadsTheBlank);
    let is_learning = run.learns.is_some();
    if checked.is_right || (is_learning && !learning_session::is_refused_once(daemon, run)) {
        return goes_from_new_to(daemon, run, BlankState::Open)
            .map(|_| ())
            .ok_or_else(|| NOT_ASKED_NOW.to_string());
    }
    let refused = goes_from_new_to(daemon, run, BlankState::Refused).ok_or(NOT_ASKED_NOW)?;
    let text = if is_learning {
        learning_session::leave_another(&refused, &checked.why)
    } else {
        coach_prompt::write_it_yourself(&refused, &checked.why)
    };
    let (daemon, session) = (Arc::clone(daemon), run.session.clone());
    tokio::spawn(async move {
        let arm = &refused.by.arm;
        if let Err(error) = runner::gives_your_part_to(&daemon, &session, arm, text).await {
            tracing::warn!(error = error.message, %session, "the Writer can't take a part back");
        }
    });
    Ok(())
}

pub async fn answer(daemon: Arc<Daemon>, params: Option<Value>) -> Result<Empty, RpcError> {
    let params = TaskBlankParams {
        session: field(params.as_ref(), "session")?,
        task: field(params.as_ref(), "task")?,
        reply: field(params.as_ref(), "reply")?,
    };
    let run = daemon.runs().get(&params.session);
    let run = run
        .filter(|run| run.task == params.task)
        .ok_or_else(|| RpcError::not_found("task", &params.task.0))?;
    if run.learns.is_some() {
        learning_session::answer_your_part(&daemon, &run, params.reply).await?;
        return Ok(Empty {});
    }
    match params.reply {
        BlankReply::Done => is_done(&daemon, &run).await?,
        BlankReply::HandBack => is_handed_back(&daemon, &run).await?,
        BlankReply::ChangeIt | BlankReply::CheckAgain | BlankReply::GoOn => {
            return Err(RpcError::invalid_request(NOT_OPEN));
        }
    }
    Ok(Empty {})
}

async fn is_done(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<(), RpcError> {
    let done = tasks::change_blank(daemon, &run.session, &run.task, |blank| {
        let blank = in_state(blank, |state| *state == BlankState::Open)?;
        is_changed(run, blank)?;
        blank.state = BlankState::Done { check: None };
        Ok(blank.clone())
    })?;
    tokio::spawn(coach_checks(Arc::clone(daemon), run.clone(), done));
    runner::goes_on_after_your_part(daemon, run).await
}

pub fn is_changed(run: &TaskRun, blank: &Blank) -> Result<(), RpcError> {
    let is_the_stub = file_as_it_is(run, &blank.repo, &blank.path) == run.learning.stub;
    if is_the_stub {
        Err(RpcError::invalid_request(NOT_CHANGED))
    } else {
        Ok(())
    }
}

async fn is_handed_back(daemon: &Arc<Daemon>, run: &TaskRun) -> Result<(), RpcError> {
    let blank = goes_back_to_the_writer(daemon, run).await?;
    let skipped = What::Skipped {
        question: Question::Blank,
        debt: Some(debt_of(daemon, run, "blank")),
        how: Some(HowSkipped::HandedBack),
        seconds: None,
    };
    save(daemon, run, &blank, skipped);
    Ok(())
}

pub async fn goes_back_to_the_writer(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
) -> Result<Blank, RpcError> {
    let changes_to = |from: BlankState, to: BlankState| {
        tasks::change_blank(daemon, &run.session, &run.task, |blank| {
            let blank = in_state(blank, |state| *state == from)?;
            blank.state = to;
            Ok(blank.clone())
        })
    };
    let blank = changes_to(BlankState::Open, BlankState::HandedBack)?;
    let text = coach_prompt::write_the_users_part(&blank);
    let given = runner::gives_your_part_to(daemon, &run.session, &blank.by.arm, text).await;
    if let Err(error) = given {
        changes_to(BlankState::HandedBack, BlankState::Open).ok();
        return Err(error);
    }
    Ok(blank)
}

pub async fn coach_checks(daemon: Arc<Daemon>, run: TaskRun, blank: Blank) {
    let prompt = |diffs: &[String]| coach_prompt::check_the_part(&blank, diffs);
    let part = CoachPart::ChecksYourPart;
    let tells = async {
        if let Err(error) = coach::tell(&daemon, &run, part, Ability::Understanding, prompt).await {
            tracing::warn!(error = error.message, "the Coach can't check your part");
            isnt_checked(&daemon, &run);
        }
    };
    let gives_up = async {
        tokio::time::sleep(daemon.config().coach.for_a_verdict).await;
        isnt_checked(&daemon, &run);
    };
    tokio::join!(tells, gives_up);
}

pub fn isnt_checked(daemon: &Daemon, run: &TaskRun) {
    if learning_session::isnt_checked(daemon, run) {
        coach::goes_from(daemon, &run.session, CoachPart::ChecksYourPart);
    }
}

pub fn is_checked(daemon: &Arc<Daemon>, run: &TaskRun, checked: Checked) -> Result<(), String> {
    let at = checked
        .at
        .map(|(path, line)| line_of_code(daemon, run, path, line))
        .transpose()?;
    let check = BlankCheck {
        is_right: checked.is_right,
        why: checked.why,
        at,
    };
    let shown = tasks::change_blank(daemon, &run.session, &run.task, |blank| {
        let waits = |state: &BlankState| *state == BlankState::Done { check: None };
        let blank = in_state(blank, waits)?;
        blank.state = BlankState::Done {
            check: Some(check.clone()),
        };
        Ok(blank.clone())
    });
    let blank = shown.map_err(|_| NOT_ASKED_NOW)?;
    coach::goes_from(daemon, &run.session, CoachPart::ChecksYourPart);
    if run.learns.is_some() {
        learning_session::your_part_is_checked(daemon, run, &check);
        return Ok(());
    }
    let outcome = if checked.is_right {
        Outcome::Right
    } else {
        Outcome::Wrong
    };
    let answer = Answer {
        question: Question::Blank,
        ability: Ability::Understanding,
        outcome,
        confidence: None,
        seconds: 0,
    };
    save(daemon, run, &blank, What::Answered(answer));
    Ok(())
}

fn save(daemon: &Arc<Daemon>, run: &TaskRun, blank: &Blank, what: What) {
    let event = Event::now(what)
        .about(vec![blank.path.clone()])
        .in_task(&run.session, Some(run.task.clone()));
    if let Err(error) = learner::record(daemon, Some(&blank.repo), event) {
        tracing::warn!(%error, "can't save how a blank went");
    }
}

fn file_as_it_is(run: &TaskRun, repo: &RepoId, path: &str) -> Option<String> {
    let path = Path::new(path);
    let is_inside = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if !is_inside {
        return None;
    }
    let bytes = fs::read(run.place_in(repo)?.folder().join(path)).ok()?;
    let hash = blake3::derive_key(STUB_CONTEXT, &bytes);
    Some(blake3::Hash::from_bytes(hash).to_hex().to_string())
}
