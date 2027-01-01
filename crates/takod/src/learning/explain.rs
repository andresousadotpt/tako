use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::explain::{
    ExplainBack, ExplainReply, ExplainState, LineOfCode, RiskyFile, TaskExplainParams,
};
use tako_protocol::guess::{AnswerWith, GuessState};
use tako_protocol::learner::{Ability, HowSkipped, Question};
use tako_protocol::task::Task;
use tako_protocol::types::{Empty, SessionId};

use super::coach::{self, CoachPart, ThenAsks};
use super::friction::{self, Form};
use super::reasons::{self, Reason, Reasons};
use super::{coach_prompt, keep};
use crate::daemon::Daemon;
use crate::learner::debt_of;
use crate::learner::events::{Answer, Event, Outcome, What};
use crate::loops::record::TaskRun;
use crate::loops::run::RunState;
use crate::loops::{changes, stakes};
use crate::params::field;
use crate::{learner, learning_session, tasks};

const WHY_ITS_SAFE: &str = "Why is this safe?";
const NOT_OPEN: &str = "This question is closed.";
const NO_SENTENCE: &str = "Write one sentence, or press Skip.";
const NOT_ASKED_NOW: &str = "tako doesn't wait for this now. End your turn.";

pub async fn prepare(daemon: &Arc<Daemon>, session: &SessionId) {
    let Some(run) = daemon.runs().get(session) else {
        return;
    };
    let is_due = run.learning.asks_why_its_safe(&run.for_task.found);
    if run.run.state != RunState::Done || !is_due || run.learns.is_some() {
        return;
    }
    let is_first = daemon.change_run(session, |run| {
        !std::mem::replace(&mut run.learning.has_an_explain_back, true)
    });
    if is_first != Some(true) {
        return;
    }
    let changed = changes::changed_files(daemon, &run).await;
    if changed.values().all(Vec::is_empty) {
        return;
    }
    let risky = stakes::first_high_stakes_file(daemon, &changed).await;
    let ready = ExplainBack {
        question: WHY_ITS_SAFE.to_string(),
        about: risky.map(|(repo, path)| RiskyFile { repo, path }),
        reasons: Vec::new(),
        state: ExplainState::Ready,
        seconds: 0,
    };
    daemon.change_run(session, |run| run.learning.reasons = None);
    let saved = tasks::change_explain(daemon, session, &run.task, |explain| {
        *explain = Some(ready);
        Ok(())
    });
    let task = daemon.task(session).filter(|task| task.task == run.task);
    if saved.is_ok() && !task.is_some_and(|task| gets_a_verdict(&task)) {
        asks(daemon, &run).await;
    }
}

pub fn gets_a_verdict(task: &Task) -> bool {
    let is_for_the_coach = task.guess.as_ref().is_some_and(|guess| {
        guess.answer_with != AnswerWith::Files && guess.state != GuessState::Peeked
    });
    is_for_the_coach && task.compares.is_empty()
}

fn asks_for_reasons(daemon: &Daemon, run: &TaskRun) -> bool {
    let is_a_pick = friction::of_the_next(daemon, run, Question::ExplainBack) == Form::Easier;
    daemon.change_run(&run.session, |run| run.learning.why_is_a_pick = is_a_pick);
    is_a_pick
}

async fn asks(daemon: &Arc<Daemon>, run: &TaskRun) {
    let part = CoachPart::AsksWhy;
    let prompt = if asks_for_reasons(daemon, run) {
        coach_prompt::ask_reasons
    } else {
        coach_prompt::ask_why
    };
    let told = coach::tell(daemon, run, part, Ability::Understanding, prompt);
    if let Err(error) = told.await {
        tracing::warn!(
            error = error.message,
            "the Coach can't ask why a change is safe"
        );
        return asks_no_more(daemon, run);
    }
    tokio::time::sleep(daemon.config().coach.for_a_question).await;
    asks_no_more(daemon, run);
}

pub fn asks_no_more(daemon: &Arc<Daemon>, run: &TaskRun) {
    if run.learns.is_some() {
        return learning_session::idea_isnt_asked(daemon, run);
    }
    if coach::is_the_newest(daemon, run) {
        coach::goes_from(daemon, &run.session, CoachPart::AsksWhy);
        saves_the_question(daemon, run, None);
    }
}

struct NewQuestion {
    text: String,
    reasons: Vec<String>,
}

pub fn is_asked(daemon: &Daemon, run: &TaskRun, text: String) {
    if run.learns.is_some() {
        return learning_session::idea_is_asked(daemon, run, text);
    }
    let reasons = Vec::new();
    saves_the_question(daemon, run, Some(NewQuestion { text, reasons }));
}

pub fn is_asked_with_reasons(
    daemon: &Daemon,
    run: &TaskRun,
    by: &ArmId,
    text: String,
    each: Vec<Reason>,
) {
    let each = reasons::in_no_telling_order(each);
    let reasons = each.iter().map(|reason| reason.text.clone()).collect();
    let by = by.clone();
    daemon.change_run(&run.session, |run| {
        run.learning.reasons = Some(Reasons { by, each });
    });
    saves_the_question(daemon, run, Some(NewQuestion { text, reasons }));
}

fn saves_the_question(daemon: &Daemon, run: &TaskRun, new: Option<NewQuestion>) {
    let has_no_pr = run
        .places
        .iter()
        .all(|(_, place)| place.worktree().is_none());
    let changed = tasks::change_explain(daemon, &run.session, &run.task, |explain| {
        let ready = explain
            .as_mut()
            .filter(|explain| explain.state == ExplainState::Ready)
            .ok_or_else(|| RpcError::invalid_request(NOT_OPEN))?;
        if let Some(new) = new {
            ready.question = new.text;
            ready.reasons = new.reasons;
        }
        if has_no_pr {
            ready.state = ExplainState::Open;
        }
        Ok(())
    });
    if let Err(error) = changed {
        tracing::debug!(error = error.message, "the question came too late");
    }
}

pub fn asks_next(daemon: &Daemon, run: &TaskRun) -> ThenAsks {
    let task = daemon.task(&run.session);
    let explain = task.and_then(|task| task.explain);
    if explain.is_none_or(|explain| explain.state != ExplainState::Ready) {
        return ThenAsks::Nothing;
    }
    let is_a_pick = asks_for_reasons(daemon, run);
    daemon.change_run(&run.session, |run| {
        if let Some(coach) = &mut run.learning.coach {
            coach.part = CoachPart::AsksWhy;
        }
    });
    if is_a_pick {
        ThenAsks::ReasonsWhyItsSafe
    } else {
        ThenAsks::WhyItsSafe
    }
}

pub fn answer(daemon: &Arc<Daemon>, params: Option<&Value>) -> Result<Empty, RpcError> {
    let params = TaskExplainParams {
        session: field(params, "session")?,
        task: field(params, "task")?,
        reply: field(params, "reply")?,
        seconds: field(params, "seconds")?,
    };
    let run = daemon.runs().get(&params.session);
    let learns = run.as_ref().is_some_and(asks_about_the_idea);
    let reasons = run.and_then(|run| run.learning.reasons);
    let (before, now) = tasks::change_explain(daemon, &params.session, &params.task, |explain| {
        let explain = explain
            .as_mut()
            .ok_or_else(|| RpcError::not_found("question", &params.task.0))?;
        let before = explain.state.clone();
        explain.state = match params.reply {
            ExplainReply::Pick { choice } => {
                picked(explain, reasons.as_ref(), choice).ok_or_else(closed)?
            }
            ExplainReply::Check { .. } if !explain.reasons.is_empty() => return Err(closed()),
            reply => in_this_session(state_after(reply, &before)?, learns),
        };
        explain.seconds = params.seconds;
        Ok((before, explain.clone()))
    })?;
    let Some(run) = daemon.runs().get(&params.session) else {
        return Ok(Empty {});
    };
    match &now.state {
        ExplainState::Checking { .. } => {
            tokio::spawn(checks(Arc::clone(daemon), run, now));
        }
        ExplainState::Skipped { .. } => {
            learning_session::explained(daemon, &run, &before, &now);
            keep::didnt_explain(daemon, &run, &now.question, &before);
        }
        ExplainState::Owed { .. } => {
            let was_answered = matches!(before, ExplainState::OneGap { .. });
            if was_answered {
                save(daemon, &run, &now, answered(Outcome::Wrong, now.seconds));
            }
            let seconds = (!was_answered).then_some(now.seconds);
            is_owed(daemon, &run, &now, HowSkipped::Skipped, seconds);
            keep::didnt_explain(daemon, &run, &now.question, &before);
        }
        ExplainState::Right { .. } if !now.reasons.is_empty() => {
            save(daemon, &run, &now, answered(Outcome::Right, now.seconds));
        }
        _ => {}
    }
    Ok(Empty {})
}

fn asks_about_the_idea(run: &TaskRun) -> bool {
    run.learns.as_ref().is_some_and(|own| own.idea.is_open)
}

fn in_this_session(state: ExplainState, learns: bool) -> ExplainState {
    match state {
        ExplainState::Owed { text } if learns => ExplainState::Skipped { text },
        state => state,
    }
}

fn picked(explain: &ExplainBack, reasons: Option<&Reasons>, choice: usize) -> Option<ExplainState> {
    let text = explain.reasons.get(choice)?;
    let reason = reasons?.each.iter().find(|reason| reason.text == *text)?;
    if explain.state != ExplainState::Open {
        return None;
    }
    let at = Some(reason.at.clone());
    Some(if reason.is_right {
        right(reason.why.clone(), at)
    } else {
        ExplainState::OneGap {
            text: text.clone(),
            gap: reason.why.clone(),
            at,
            can_try_again: false,
        }
    })
}

fn closed() -> RpcError {
    RpcError::invalid_request(NOT_OPEN)
}

fn state_after(reply: ExplainReply, now: &ExplainState) -> Result<ExplainState, RpcError> {
    match (reply, now) {
        (ExplainReply::Ask, ExplainState::Ready) => Ok(ExplainState::Open),
        (ExplainReply::Ask, _) => Ok(now.clone()),
        (ExplainReply::Check { text }, _) if text.trim().is_empty() => {
            Err(RpcError::invalid_request(NO_SENTENCE))
        }
        (ExplainReply::Check { text }, ExplainState::Open) => Ok(ExplainState::Checking {
            text,
            is_second: false,
        }),
        (
            ExplainReply::Check { text },
            ExplainState::OneGap {
                can_try_again: true,
                ..
            },
        ) => Ok(ExplainState::Checking {
            text,
            is_second: true,
        }),
        (ExplainReply::Check { text }, ExplainState::NotChecked { is_second, .. }) => {
            Ok(ExplainState::Checking {
                text,
                is_second: *is_second,
            })
        }
        (ExplainReply::Skip, ExplainState::NotChecked { text, .. }) => Ok(ExplainState::Owed {
            text: Some(text.clone()),
        }),
        (ExplainReply::Skip, ExplainState::Open) => Ok(ExplainState::Owed { text: None }),
        (
            ExplainReply::Skip,
            ExplainState::OneGap { text, .. } | ExplainState::Checking { text, .. },
        ) => Ok(ExplainState::Owed {
            text: Some(text.clone()),
        }),
        _ => Err(closed()),
    }
}

async fn checks(daemon: Arc<Daemon>, run: TaskRun, explain: ExplainBack) {
    let ExplainState::Checking { text, .. } = &explain.state else {
        return;
    };
    let learns = asks_about_the_idea(&run);
    let prompt = |diffs: &[String]| {
        if learns {
            learning_session::check_the_idea(&explain.question, text)
        } else {
            coach_prompt::check(&explain.question, text, diffs)
        }
    };
    let part = CoachPart::ChecksWhy;
    let tells = async {
        let told = coach::tell(&daemon, &run, part, Ability::Understanding, prompt);
        if let Err(error) = told.await {
            tracing::warn!(error = error.message, "the Coach can't check a sentence");
            is_late(&daemon, &run, &explain.state);
        }
    };
    let gives_up = async {
        tokio::time::sleep(daemon.config().coach.for_a_sentence).await;
        is_late(&daemon, &run, &explain.state);
    };
    tokio::join!(tells, gives_up);
}

pub fn gave_no_answer(daemon: &Arc<Daemon>, run: &TaskRun) {
    let explain = daemon.task(&run.session).and_then(|task| task.explain);
    if let Some(ExplainBack { state, .. }) = explain
        && matches!(state, ExplainState::Checking { .. })
    {
        is_late(daemon, run, &state);
    }
}

fn is_late(daemon: &Arc<Daemon>, run: &TaskRun, checked: &ExplainState) {
    let ExplainState::Checking { text, is_second } = checked else {
        return;
    };
    if asks_about_the_idea(run) {
        return isnt_checked(daemon, run, checked, text, *is_second);
    }
    let owed = tasks::change_explain(daemon, &run.session, &run.task, |explain| {
        let explain = waiting_for(explain, checked)?;
        explain.state = ExplainState::Owed {
            text: Some(text.clone()),
        };
        Ok(explain.clone())
    });
    if let Ok(owed) = owed {
        coach::goes_from(daemon, &run.session, CoachPart::ChecksWhy);
        let seconds = Some(owed.seconds);
        is_owed(daemon, run, &owed, HowSkipped::NotChecked, seconds);
    }
}

fn isnt_checked(
    daemon: &Daemon,
    run: &TaskRun,
    checked: &ExplainState,
    text: &str,
    is_second: bool,
) {
    let changed = tasks::change_explain(daemon, &run.session, &run.task, |explain| {
        waiting_for(explain, checked)?.state = ExplainState::NotChecked {
            text: text.to_string(),
            is_second,
        };
        Ok(())
    });
    if changed.is_ok() {
        coach::goes_from(daemon, &run.session, CoachPart::ChecksWhy);
    }
}

fn waiting_for<'a>(
    explain: &'a mut Option<ExplainBack>,
    checked: &ExplainState,
) -> Result<&'a mut ExplainBack, RpcError> {
    explain
        .as_mut()
        .filter(|explain| explain.state == *checked)
        .ok_or_else(|| RpcError::invalid_request(NOT_OPEN))
}

#[derive(Debug)]
pub struct Checked {
    pub is_right: bool,
    pub why: String,
    pub at: Option<(String, u32)>,
}

pub fn check(daemon: &Arc<Daemon>, arm: &ArmId, checked: Checked) -> Result<(), String> {
    let (run, _) = coach::coach_of(daemon, arm).ok_or(NOT_ASKED_NOW)?;
    let explain = daemon.task(&run.session).and_then(|task| task.explain);
    let waits = explain.map(|explain| explain.state);
    let Some(before @ ExplainState::Checking { text, is_second }) = &waits else {
        return Err(NOT_ASKED_NOW.to_string());
    };
    let at = checked
        .at
        .map(|(path, line)| line_of_code(daemon, &run, path, line))
        .transpose()?;
    let (state, outcome) = match (checked.is_right, is_second) {
        (true, false) => (right(checked.why, at), Some(Outcome::Right)),
        (true, true) => (right(checked.why, at), Some(Outcome::Close)),
        (false, _) => {
            let gap = ExplainState::OneGap {
                text: text.clone(),
                gap: checked.why,
                at,
                can_try_again: !is_second,
            };
            (gap, None)
        }
    };
    let shown = tasks::change_explain(daemon, &run.session, &run.task, |explain| {
        let explain = waiting_for(explain, before)?;
        explain.state = state;
        Ok(explain.clone())
    });
    let shown = shown.map_err(|_| NOT_ASKED_NOW)?;
    coach::goes_from(daemon, &run.session, CoachPart::ChecksWhy);
    if asks_about_the_idea(&run) {
        learning_session::explained(daemon, &run, before, &shown);
        return Ok(());
    }
    if let Some(outcome) = outcome {
        save(daemon, &run, &shown, answered(outcome, shown.seconds));
    }
    Ok(())
}

fn right(why: String, at: Option<LineOfCode>) -> ExplainState {
    ExplainState::Right { why, at }
}

pub fn line_of_code(
    daemon: &Daemon,
    run: &TaskRun,
    path: String,
    line: u32,
) -> Result<LineOfCode, String> {
    let repo = changes::repo_with_line(daemon, run, &path, line)
        .ok_or_else(|| format!("{path} has no line {line} that the user may see."))?;
    Ok(LineOfCode { repo, path, line })
}

fn answered(outcome: Outcome, seconds: u32) -> What {
    What::Answered(Answer {
        question: Question::ExplainBack,
        ability: Ability::Understanding,
        outcome,
        confidence: None,
        seconds,
    })
}

fn is_owed(
    daemon: &Arc<Daemon>,
    run: &TaskRun,
    explain: &ExplainBack,
    how: HowSkipped,
    seconds: Option<u32>,
) {
    let skipped = What::Skipped {
        question: Question::ExplainBack,
        debt: Some(debt_of(daemon, run, "explain")),
        how: Some(how),
        seconds,
    };
    save(daemon, run, explain, skipped);
}

fn save(daemon: &Arc<Daemon>, run: &TaskRun, explain: &ExplainBack, what: What) {
    let about = explain.about.as_ref();
    let first = run.places.first().map(|(repo, _)| repo);
    let repo = about.map(|file| &file.repo).or(first);
    let files = about.map(|file| file.path.clone()).into_iter().collect();
    let event = Event::now(what)
        .about(files)
        .in_task(&run.session, Some(run.task.clone()));
    if let Err(error) = learner::record(daemon, repo, event) {
        tracing::warn!(%error, "can't save how you explained a change");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(text: &str) -> ExplainReply {
        ExplainReply::Check {
            text: text.to_string(),
        }
    }

    fn one_gap(can_try_again: bool) -> ExplainState {
        ExplainState::OneGap {
            text: "The client waits.".to_string(),
            gap: "Waiting makes it rarer.".to_string(),
            at: None,
            can_try_again,
        }
    }

    #[test]
    fn you_can_try_once_more_and_always_go_on() {
        let again = state_after(check("The key."), &one_gap(true)).unwrap();
        let second = ExplainState::Checking {
            text: "The key.".to_string(),
            is_second: true,
        };
        assert_eq!(again, second);
        assert!(state_after(check("The key."), &one_gap(false)).is_err());
        let kept = Some("The client waits.".to_string());
        for state in [one_gap(true), one_gap(false)] {
            let owed = state_after(ExplainReply::Skip, &state).unwrap();
            assert_eq!(owed, ExplainState::Owed { text: kept.clone() });
        }
    }

    #[test]
    fn a_sentence_needs_words_and_an_open_question() {
        assert!(state_after(check("  "), &ExplainState::Open).is_err());
        assert!(state_after(check("The key."), &ExplainState::Open).is_ok());
        assert!(state_after(check("The key."), &ExplainState::Ready).is_err());
        assert!(state_after(check("The key."), &one_gap(false)).is_err());
    }

    #[test]
    fn asking_again_changes_nothing() {
        let asks = |state| state_after(ExplainReply::Ask, state).unwrap();
        assert_eq!(asks(&ExplainState::Ready), ExplainState::Open);
        assert_eq!(asks(&one_gap(true)), one_gap(true));
    }
}
