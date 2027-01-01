use tako_protocol::blank::{Blank, BlankState};
use tako_protocol::evidence::Evidence;
use tako_protocol::explain::{ExplainBack, ExplainState, LineOfCode};
use tako_protocol::guess::{AnswerWith, Guess, GuessAnswer, GuessState};
use tako_protocol::learning_session::{LearningSession, Pretest, ShownAt, Topic};
use tako_protocol::task::{
    Compare, Found, LoopRun, LoopRunState, LoopStopped, Plan, StakesWentUp, Step, Task,
};
use tako_protocol::trace::{Trace, TraceNow};
use tako_redact::redact;

pub fn redact_task(task: &mut Task, known_values: &[String]) {
    let hide = |text: &mut String| *text = redact(text, known_values);
    hide(&mut task.prompt);
    if let Some(Plan {
        found: Found { area, .. },
        steps,
        by,
        arms,
        stakes_went_up,
        ..
    }) = &mut task.plan
    {
        by.iter_mut().for_each(|by| hide(&mut by.name));
        arms.iter_mut().for_each(|arm| hide(&mut arm.name));
        area.iter_mut().for_each(hide);
        if let Some(StakesWentUp { name, path }) = stakes_went_up {
            hide(name);
            hide(path);
        }
        steps.iter_mut().for_each(|Step { text, .. }| hide(text));
    }
    if let Some(guess) = &mut task.guess {
        texts_of_the_guess(guess).into_iter().for_each(hide);
    }
    for evidence in &mut task.evidence {
        texts_of_the_evidence(evidence).into_iter().for_each(hide);
    }
    if let Some(explain) = &mut task.explain {
        texts_of_the_explain(explain).into_iter().for_each(hide);
    }
    if let Some(blank) = &mut task.blank {
        texts_of_the_blank(blank).into_iter().for_each(hide);
    }
    if let Some(learning) = &mut task.learning {
        texts_of_the_learning_session(learning)
            .into_iter()
            .for_each(hide);
    }
    for compare in &mut task.compares {
        texts_of(compare).for_each(hide);
    }
    if let Some(run) = &mut task.run {
        texts_in(run).into_iter().for_each(hide);
    }
}

fn texts_of_the_guess(guess: &mut Guess) -> Vec<&mut String> {
    let mut texts = vec![&mut guess.question];
    texts.extend(&mut guess.found_by);
    if let AnswerWith::Choice { choices } = &mut guess.answer_with {
        texts.extend(choices);
    }
    if let GuessState::Guessed { answer, .. } = &mut guess.state {
        match answer {
            GuessAnswer::Words { text } => texts.push(text),
            GuessAnswer::Files { files } => {
                texts.extend(files.iter_mut().map(|file| &mut file.path))
            }
            GuessAnswer::Choice { .. } => {}
        }
    }
    texts
}

fn texts_of_the_evidence(evidence: &mut Evidence) -> Vec<&mut String> {
    let Evidence {
        by,
        idea,
        text,
        code,
        source,
        ..
    } = evidence;
    let mut texts = vec![&mut by.name, text, source];
    texts.extend(idea.as_mut().map(|idea| &mut idea.text));
    texts.extend(code);
    texts
}

fn texts_of_the_explain(explain: &mut ExplainBack) -> Vec<&mut String> {
    let mut texts = vec![&mut explain.question];
    texts.extend(explain.about.as_mut().map(|file| &mut file.path));
    texts.extend(&mut explain.reasons);
    let mut line = None;
    match &mut explain.state {
        ExplainState::Ready | ExplainState::Open => {}
        ExplainState::Checking { text, .. } => texts.push(text),
        ExplainState::OneGap { text, gap, at, .. } => {
            texts.extend([text, gap]);
            line = at.as_mut();
        }
        ExplainState::Right { why, at } => {
            texts.push(why);
            line = at.as_mut();
        }
        ExplainState::NotChecked { text, .. } => texts.push(text),
        ExplainState::Owed { text } | ExplainState::Skipped { text } => texts.extend(text),
    }
    texts.extend(line.map(|LineOfCode { path, .. }| path));
    texts
}

fn texts_of_the_blank(blank: &mut Blank) -> Vec<&mut String> {
    let mut texts = vec![
        &mut blank.by.name,
        &mut blank.path,
        &mut blank.name,
        &mut blank.decide,
    ];
    if let BlankState::Done { check: Some(check) } = &mut blank.state {
        texts.push(&mut check.why);
        texts.extend(check.at.as_mut().map(|line| &mut line.path));
    }
    if let Some(versions) = &mut blank.versions {
        texts.push(&mut versions.writers);
        texts.extend(&mut versions.yours);
    }
    texts
}

fn texts_of_the_learning_session(learning: &mut LearningSession) -> Vec<&mut String> {
    let Topic {
        name,
        files,
        concepts,
        ..
    } = &mut learning.topic;
    let mut texts = vec![name];
    texts.extend(files.iter_mut().chain(concepts));
    match &mut learning.pretest {
        Some(Pretest::Asks { text, choices, .. }) => {
            texts.push(text);
            texts.extend(choices);
        }
        Some(Pretest::Shows { answers, look_for }) => {
            texts.push(look_for);
            for own in answers {
                texts.push(&mut own.answer);
                texts.push(match &mut own.at {
                    ShownAt::Code(line) => &mut line.path,
                    ShownAt::Page { url } => url,
                });
            }
        }
        Some(Pretest::Coming | Pretest::NotReady) | None => {}
    }
    if let Some(trace) = &mut learning.trace {
        texts.extend(texts_of_the_trace(trace));
    }
    texts
}

fn texts_of_the_trace(trace: &mut Trace) -> Vec<&mut String> {
    let mut texts = vec![&mut trace.follow];
    texts.extend(trace.files.iter_mut().map(|file| &mut file.path));
    texts.extend(trace.hops.iter_mut().map(|hop| &mut hop.name));
    texts.extend(&mut trace.about_your_guess);
    texts.extend(&mut trace.first_change);
    if let TraceNow::Asks { question, hint, .. } = &mut trace.now {
        texts.push(question);
        texts.extend(hint);
    }
    texts
}

fn texts_in(run: &mut LoopRun) -> Vec<&mut String> {
    let mut texts: Vec<&mut String> = Vec::new();
    match &mut run.state {
        LoopRunState::WaitsForYou { text, write_to } => {
            texts.extend(text);
            texts.extend(write_to);
        }
        LoopRunState::Stopped { why } => match why {
            LoopStopped::ArmFailed { name, error } => {
                texts.push(name);
                texts.extend(error);
            }
            LoopStopped::ByYou { name } => texts.push(name),
            LoopStopped::SaidNoTooOften {
                name, why, back_to, ..
            } => {
                texts.extend([name, why]);
                texts.extend(back_to);
            }
            LoopStopped::TakodCrashed | LoopStopped::NoSource => {}
        },
        LoopRunState::Running
        | LoopRunState::WaitsForGo
        | LoopRunState::WaitsForYourPart
        | LoopRunState::Done => {}
    }
    for stage in &mut run.stages {
        texts.push(&mut stage.name);
        texts.extend(stage.arms.iter_mut().map(|arm| &mut arm.name));
    }
    for words in &mut run.your_words {
        texts.extend(&mut words.to);
        texts.push(&mut words.text);
    }
    if let Some(back) = &mut run.sent_back {
        texts.extend([&mut back.name, &mut back.why]);
    }
    texts
}

fn texts_of(compare: &mut Compare) -> impl Iterator<Item = &mut String> {
    let guess = compare.guess.iter_mut().map(|part| &mut part.text);
    let result = compare.result.iter_mut().map(|part| &mut part.text);
    let pins = compare
        .pins
        .iter_mut()
        .flat_map(|pin| [&mut pin.path, &mut pin.text]);
    [
        &mut compare.question,
        &mut compare.why,
        &mut compare.by.name,
    ]
    .into_iter()
    .chain(&mut compare.follow_up)
    .chain(guess)
    .chain(result)
    .chain(pins)
}

#[cfg(test)]
mod tests {
    use tako_redact::REDACTED;
    use tako_testkit::{SAMPLE_TASKS, sample, sample_task};

    use super::*;

    #[test]
    fn every_text_loses_its_secrets() {
        let token = sample::github_token();
        let value = sample::password();
        let mut task = sample_task("compare-open");
        let secret = format!("use {token} or {value}");
        let plan = task.plan.as_mut().unwrap();
        plan.found.area = Some(secret.clone());
        plan.steps[0].text = secret.clone();
        plan.arms[0].name = secret.clone();
        plan.by.as_mut().unwrap().name = secret.clone();
        task.prompt = secret.clone();
        let compare = &mut task.compares[0];
        texts_of(compare).for_each(|text| *text = secret.clone());
        redact_task(&mut task, std::slice::from_ref(&value));
        let shown = serde_json::to_string(&task).unwrap();
        assert!(!shown.contains(&token), "{shown}");
        assert!(!shown.contains(&value), "{shown}");
        assert_eq!(
            task.plan.unwrap().steps[0].text,
            format!("use {REDACTED} or {REDACTED}")
        );
    }

    #[test]
    fn ids_stay() {
        let mut task = sample_task("compare-open");
        let before = task.clone();
        redact_task(&mut task, &["s3".to_string()]);
        assert_eq!(task.compares[0].by, before.compares[0].by);
        assert_eq!(task.compares[0].step, before.compares[0].step);
    }

    #[test]
    fn a_task_with_no_secret_stays_the_same() {
        for name in SAMPLE_TASKS {
            let mut task = sample_task(name);
            redact_task(&mut task, &[]);
            assert_eq!(task, sample_task(name));
        }
    }
}
