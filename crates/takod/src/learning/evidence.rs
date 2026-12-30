use std::collections::BTreeMap;

use tako_protocol::RpcError;
use tako_protocol::evidence::{Evidence, EvidenceVerdict, Idea};
use tako_protocol::guess::{GuessAnswer, GuessState};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{Author, Plan, Step, StepId, StepState};
use tako_protocol::types::SessionId;

use super::coach_prompt::in_words;
use super::guess::COMPARE;
use crate::daemon::Daemon;
use crate::loops::record::{RunArm, TaskRun};
use crate::tasks;

#[derive(Debug)]
pub struct Found {
    pub verdict: EvidenceVerdict,
    pub text: String,
    pub code: Option<String>,
    pub source: String,
}

pub fn adds_evidence(run: &TaskRun, arm: &RunArm) -> bool {
    run.learning.shows_evidence() && !arm.writes_the_plan && run.is_before(&arm.stage, COMPARE)
}

pub fn add(
    daemon: &Daemon,
    run: &TaskRun,
    arm: &RunArm,
    found: Found,
    most: usize,
) -> Result<(), RpcError> {
    let plan = daemon.task(&run.session).and_then(|task| task.plan);
    let evidence = Evidence {
        by: Author {
            name: arm.shown_name.clone(),
            arm: arm.arm.clone(),
        },
        repo: arm.repo.clone(),
        idea: plan.and_then(|plan| idea_of(&plan, run, arm)),
        verdict: found.verdict,
        text: found.text,
        code: found.code,
        source: found.source,
    };
    tasks::add_evidence(daemon, &run.session, &run.task, evidence, most)
}

fn idea_of(plan: &Plan, run: &TaskRun, arm: &RunArm) -> Option<Idea> {
    let own = arm.own_step.as_ref()?;
    let at = plan.steps.iter().position(|step| step.step == *own)?;
    Some(Idea {
        number: at + 1,
        text: plan.steps[at].text.clone(),
        yours: run.learning.your_idea.as_ref() == Some(own),
    })
}

pub fn your_idea_is_a_step(daemon: &Daemon, session: &SessionId) {
    let Some(run) = daemon.runs().get(session) else {
        return;
    };
    if !run.learning.shows_evidence() || run.learning.your_idea.is_some() {
        return;
    }
    let Some(guess) = daemon.task(session).and_then(|task| task.guess) else {
        return;
    };
    let GuessState::Guessed { answer, .. } = &guess.state else {
        return;
    };
    if matches!(answer, GuessAnswer::Files { .. }) {
        return;
    }
    let text = in_words(&guess, answer);
    let step = Step {
        step: StepId(String::new()),
        text: text.split_whitespace().collect::<Vec<_>>().join(" "),
        repo: None,
        size: None,
        state: StepState::Waiting,
        changed: None,
    };
    match tasks::put_step_first(daemon, session, &run.task, step) {
        Ok(step) => {
            daemon.change_run(session, |run| run.learning.your_idea = Some(step));
        }
        Err(error) => tracing::warn!(error = error.message, "no arm can test your idea"),
    }
}

pub fn that_counts(evidence: &[Evidence]) -> Vec<&Evidence> {
    let causes: Vec<&Evidence> = evidence.iter().filter(|one| one.is_the_cause()).collect();
    if causes.is_empty() {
        evidence.iter().collect()
    } else {
        causes
    }
}

pub fn files_of(run: &TaskRun, evidence: &[&Evidence]) -> BTreeMap<RepoId, Vec<String>> {
    let mut files: BTreeMap<RepoId, Vec<String>> = BTreeMap::new();
    for one in evidence {
        let Some(place) = run.place_in(&one.repo) else {
            continue;
        };
        let of_repo = files.entry(one.repo.clone()).or_default();
        for (path, _) in one.lines() {
            let path = path.trim_start_matches("./");
            let is_new = !of_repo.iter().any(|known| known == path);
            if is_new && is_inside(path) && place.folder().join(path).is_file() {
                of_repo.push(path.to_string());
            }
        }
    }
    files.retain(|_, files| !files.is_empty());
    files
}

fn is_inside(path: &str) -> bool {
    let mut parts = std::path::Path::new(path).components();
    parts.all(|part| matches!(part, std::path::Component::Normal(_)))
}

pub fn author_of_the_cause(evidence: &[Evidence]) -> Option<&Author> {
    let cause = evidence.iter().find(|one| one.is_the_cause())?;
    Some(&cause.by)
}
