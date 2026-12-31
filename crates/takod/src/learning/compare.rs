use std::collections::BTreeMap;
use std::sync::Arc;

use tako_protocol::evidence::Evidence;
use tako_protocol::guess::{AnswerWith, Guess, GuessAnswer, GuessState, GuessedFile};
use tako_protocol::learner::{Ability, HowSkipped, Question};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    Author, Compare, CompareId, CompareOutcome, CompareState, Confidence, DiffSide, GuessPart, Pin,
    PinKind, ResultPart, Task,
};
use tako_protocol::types::SessionId;

use super::coach;
use super::coach_prompt::in_words;
use super::evidence;
use super::guess::COMPARE;
use super::keep;
use super::of_run::AsksYou;
use crate::daemon::Daemon;
use crate::git::changes::Change;
use crate::learner::debt_of;
use crate::learner::events::{Answer, Event, Outcome, What};
use crate::loops::changes;
use crate::loops::record::{RunArm, TaskRun};
use crate::loops::run::RunState;
use crate::{learner, tasks};

const NEEDS_A_GUESS: &str = "Put the user's answer in guess, cut into parts.";
const HAD_NO_GUESS: &str = "The user had no guess. Leave guess empty.";
const MOST_FILES_IN_AN_EVENT: usize = 10;

const LONGEST_LINE: usize = 80;
const NOTHING_PROVEN: &str = "No idea is proven yet.";

type Changes = BTreeMap<RepoId, Vec<Change>>;
type Files = BTreeMap<RepoId, Vec<String>>;

pub async fn make_when_both_are_there(daemon: &Arc<Daemon>, session: &SessionId) {
    let Some(run) = daemon.runs().get(session) else {
        return;
    };
    let is_there = run.is_past(COMPARE) || run.run.state == RunState::Done;
    let task = daemon.task(session).filter(|task| task.task == run.task);
    let (Some(task), true) = (task, is_there) else {
        return;
    };
    let Some(ended) = Ended::of(&run, &task) else {
        return;
    };
    let is_first = daemon.change_run(session, |run| {
        !std::mem::replace(&mut run.learning.has_compared, true)
    });
    if is_first != Some(true) {
        return;
    }
    let changed = changes::changes(daemon, &run).await;
    if changed.values().all(Vec::is_empty) && run.learning.question.is_none() {
        return;
    }
    let question = run.learning.guess_type();
    let what = match ended {
        Ended::Owed { how, seconds } => {
            if how == HowSkipped::LearningOff {
                let left_out = What::NotAsked { question };
                let files = files_about(&run, &task.evidence, &changed);
                save(daemon, &run, &left_out, files);
            }
            What::Skipped {
                question,
                debt: Some(debt_of(daemon, &run, "guess")),
                how: Some(how),
                seconds,
            }
        }
        Ended::Asked { guess, by } => {
            if guess.answer_with != AnswerWith::Files {
                return coach::judges(daemon, &run, &guess).await;
            }
            let compare = by_rule(&guess, by, &changed);
            let what = what_happened(question, &guess, &compare, Ability::Reading);
            if !show(daemon, &run, compare) {
                return;
            }
            what
        }
    };
    save(
        daemon,
        &run,
        &what,
        files_about(&run, &task.evidence, &changed),
    );
}

enum Ended {
    Asked {
        guess: Guess,
        by: Author,
    },
    Owed {
        how: HowSkipped,
        seconds: Option<u32>,
    },
}

impl Ended {
    fn of(run: &TaskRun, task: &Task) -> Option<Ended> {
        match &task.guess {
            Some(guess) => match guess.state {
                GuessState::Coming | GuessState::Open => None,
                GuessState::Peeked => Some(Ended::Owed {
                    how: HowSkipped::Peeked,
                    seconds: Some(guess.seconds),
                }),
                GuessState::Guessed { .. } | GuessState::Gap => Some(Ended::Asked {
                    guess: guess.clone(),
                    by: who_did_it(run, &task.evidence)?,
                }),
            },
            None => {
                let asks = run.learning.asks_for_a_guess(&run.for_task.found);
                (asks == AsksYou::NotButOwed).then_some(Ended::Owed {
                    how: HowSkipped::LearningOff,
                    seconds: None,
                })
            }
        }
    }
}

pub fn evidence_of(daemon: &Daemon, run: &TaskRun) -> Vec<Evidence> {
    let task = daemon
        .task(&run.session)
        .filter(|task| task.task == run.task);
    task.map(|task| task.evidence).unwrap_or_default()
}

fn was_found(run: &TaskRun, evidence: &[Evidence], changed: &Changes) -> bool {
    let no_file_changed = changed.values().all(Vec::is_empty);
    run.learning.question.is_some() && (no_file_changed || !evidence.is_empty())
}

fn who_did_it(run: &TaskRun, evidence: &[Evidence]) -> Option<Author> {
    if let Some(author) = evidence::author_of_the_cause(evidence) {
        return Some(author.clone());
    }
    let writer = run.arms.iter().find(|arm| arm.may_edit);
    let RunArm {
        arm, shown_name, ..
    } = writer.or(run.arms.last())?;
    Some(Author {
        name: shown_name.clone(),
        arm: arm.clone(),
    })
}

fn by_rule(guess: &Guess, by: Author, changed: &Changes) -> Compare {
    let (picked, confidence): (&[GuessedFile], Option<Confidence>) = match &guess.state {
        GuessState::Guessed {
            answer: GuessAnswer::Files { files },
            confidence,
        } => (files, Some(*confidence)),
        _ => (&[], None),
    };
    let touched = touched(changed);
    let named = |file: &GuessedFile| named(file, changed);
    let found = picked.iter().filter(|file| touched.contains(file)).count();
    Compare {
        compare: CompareId(String::new()),
        state: CompareState::Open,
        step: None,
        by,
        question: guess.question.clone(),
        confidence,
        guess: picked
            .iter()
            .map(|file| GuessPart {
                text: named(file),
                right: touched.contains(file),
            })
            .collect(),
        result: touched
            .iter()
            .map(|file| ResultPart {
                text: named(file),
                surprise: !picked.is_empty() && !picked.contains(file),
            })
            .collect(),
        why: why(touched.len(), found, !picked.is_empty()),
        follow_up: None,
        practice_due: None,
        pins: Vec::new(),
        not_checked: false,
        was_found: false,
    }
}

fn touched(changed: &Changes) -> Vec<GuessedFile> {
    let of_a_repo = |(repo, changes): (&RepoId, &Vec<Change>)| {
        let file = |change: &Change| GuessedFile {
            repo: repo.clone(),
            path: change.path.clone(),
        };
        changes.iter().map(file).collect::<Vec<_>>()
    };
    changed.iter().flat_map(of_a_repo).collect()
}

fn named(file: &GuessedFile, changed: &Changes) -> String {
    let repo = file.repo.0.rsplit('/').next().unwrap_or_default();
    if changed.len() > 1 {
        format!("{repo}: {}", file.path)
    } else {
        file.path.clone()
    }
}

fn show(daemon: &Daemon, run: &TaskRun, compare: Compare) -> bool {
    tasks::add_compare(daemon, &run.session, &run.task, compare)
        .inspect_err(|error| {
            tracing::warn!(
                error = error.message,
                "can't show your guess and the result"
            );
        })
        .is_ok()
}

pub async fn show_unchecked(daemon: &Arc<Daemon>, run: &TaskRun, guess: &Guess) {
    let changed = changes::changes(daemon, run).await;
    let evidence = evidence_of(daemon, run);
    let Some(by) = who_did_it(run, &evidence) else {
        return;
    };
    let result = unchecked_result(run, &evidence, &changed);
    let compare = Compare {
        was_found: was_found(run, &evidence, &changed),
        ..unchecked(guess, by, result)
    };
    show(daemon, run, compare);
    keep::starts_when_it_is_time(daemon, &run.session).await;
}

fn unchecked_result(run: &TaskRun, evidence: &[Evidence], changed: &Changes) -> Vec<String> {
    if run.learning.looks_for_a_cause() && run.learning.question.is_some() {
        let causes = evidence.iter().filter(|one| one.is_the_cause());
        let causes: Vec<String> = causes.map(|cause| first_line(&cause.text)).collect();
        return if causes.is_empty() {
            vec![NOTHING_PROVEN.to_string()]
        } else {
            causes
        };
    }
    let files = touched(changed);
    if files.is_empty() {
        let handoff = run.arms.iter().rev().find_map(|arm| arm.handoff.as_ref());
        return handoff
            .map(|handoff| first_line(&handoff.summary))
            .into_iter()
            .collect();
    }
    files.iter().map(|file| named(file, changed)).collect()
}

fn first_line(text: &str) -> String {
    let line = text.lines().find(|line| !line.trim().is_empty());
    let line = line.unwrap_or_default().trim();
    if line.chars().count() <= LONGEST_LINE {
        return line.to_string();
    }
    let start: String = line.chars().take(LONGEST_LINE).collect();
    format!("{}…", start.trim_end())
}

fn unchecked(guess: &Guess, by: Author, result_lines: Vec<String>) -> Compare {
    let (parts, confidence) = match &guess.state {
        GuessState::Guessed { answer, confidence } => {
            let yours = GuessPart {
                text: in_words(guess, answer),
                right: false,
            };
            (vec![yours], Some(*confidence))
        }
        _ => (Vec::new(), None),
    };
    let result = |text: String| ResultPart {
        text,
        surprise: false,
    };
    Compare {
        compare: CompareId(String::new()),
        state: CompareState::Open,
        step: None,
        by,
        question: guess.question.clone(),
        confidence,
        guess: parts,
        result: result_lines.into_iter().map(result).collect(),
        why: String::new(),
        follow_up: None,
        practice_due: None,
        pins: Vec::new(),
        not_checked: true,
        was_found: false,
    }
}

#[derive(Debug)]
pub struct Verdict {
    pub guess: Vec<GuessPart>,
    pub result: Vec<ResultPart>,
    pub why: String,
    pub follow_up: Option<String>,
    pub pins: Vec<PinAt>,
}

#[derive(Debug)]
pub struct PinAt {
    pub kind: PinKind,
    pub path: String,
    pub line: u32,
}

pub struct Checked {
    compare: Compare,
    files: Files,
}

impl Checked {
    pub async fn of(
        daemon: &Arc<Daemon>,
        run: &TaskRun,
        guess: &Guess,
        verdict: Verdict,
    ) -> Result<Checked, String> {
        let confidence = match &guess.state {
            GuessState::Guessed { confidence, .. } => Some(*confidence),
            _ => None,
        };
        match (confidence, verdict.guess.is_empty()) {
            (Some(_), true) => return Err(NEEDS_A_GUESS.to_string()),
            (None, false) => return Err(HAD_NO_GUESS.to_string()),
            _ => {}
        }
        let changed = changes::changes(daemon, run).await;
        let evidence = evidence_of(daemon, run);
        let pins = verdict.pins.into_iter();
        let pins: Result<Vec<Pin>, String> =
            pins.map(|at| pin(daemon, run, &changed, at)).collect();
        let compare = Compare {
            compare: CompareId(String::new()),
            state: CompareState::Open,
            step: None,
            by: who_did_it(run, &evidence).ok_or("No arm did this task.")?,
            question: guess.question.clone(),
            confidence,
            guess: verdict.guess,
            result: verdict.result,
            why: verdict.why,
            follow_up: verdict.follow_up,
            practice_due: None,
            pins: pins?,
            not_checked: false,
            was_found: was_found(run, &evidence, &changed),
        };
        let files = files_about(run, &evidence, &changed);
        Ok(Checked { compare, files })
    }

    pub fn show(self, daemon: &Arc<Daemon>, run: &TaskRun, guess: &Guess, ability: Ability) {
        let question = run.learning.guess_type();
        let what = what_happened(question, guess, &self.compare, ability);
        if show(daemon, run, self.compare) {
            save(daemon, run, &what, self.files);
        }
        let (daemon, session) = (Arc::clone(daemon), run.session.clone());
        tokio::spawn(async move { keep::starts_when_it_is_time(&daemon, &session).await });
    }
}

fn pin(daemon: &Daemon, run: &TaskRun, changed: &Changes, at: PinAt) -> Result<Pin, String> {
    let PinAt { kind, path, line } = at;
    let has_it =
        |(_, changes): &(&RepoId, &Vec<Change>)| changes.iter().any(|change| change.path == path);
    let found = changed.iter().find(has_it).map(|(repo, _)| repo.clone());
    let repo = found.ok_or_else(|| format!("{path} isn't in the diff."))?;
    let text = changes::line_of(daemon, run, &repo, &path, line)
        .ok_or_else(|| format!("{path} has no line {line} that the user may see."))?;
    Ok(Pin {
        kind,
        repo,
        path,
        side: DiffSide::New,
        line,
        text,
    })
}

fn why(touched: usize, found: usize, you_guessed: bool) -> String {
    let changed = match touched {
        1 => "1 file changed.".to_string(),
        many => format!("{many} files changed."),
    };
    match found {
        _ if !you_guessed => changed,
        0 => format!("{changed} You named none of them."),
        all if all == touched && touched == 1 => format!("{changed} You named it."),
        all if all == touched => format!("{changed} You named all of them."),
        some => format!("{changed} You named {some} of them."),
    }
}

fn what_happened(question: Question, guess: &Guess, compare: &Compare, ability: Ability) -> What {
    let seconds = guess.seconds;
    let outcome = match compare.outcome() {
        CompareOutcome::Right => Outcome::Right,
        CompareOutcome::Close => Outcome::Close,
        CompareOutcome::Surprise => Outcome::Wrong,
        CompareOutcome::Gap | CompareOutcome::NotChecked => {
            return What::Gap {
                question,
                ability,
                seconds,
            };
        }
    };
    What::Answered(Answer {
        question,
        ability,
        outcome,
        confidence: compare.confidence,
        seconds,
    })
}

fn files_about(run: &TaskRun, evidence: &[Evidence], changed: &Changes) -> Files {
    let proven = evidence::files_of(run, &evidence::that_counts(evidence));
    if !proven.is_empty() {
        return proven;
    }
    let changed = changed.iter().filter(|(_, changes)| !changes.is_empty());
    let changed: Files = changed
        .map(|(repo, changes)| (repo.clone(), most_changed(changes)))
        .collect();
    if !changed.is_empty() || run.learning.question.is_none() {
        return changed;
    }
    let first = run.places.first();
    first
        .map(|(repo, _)| (repo.clone(), Vec::new()))
        .into_iter()
        .collect()
}

fn save(daemon: &Arc<Daemon>, run: &TaskRun, what: &What, about: Files) {
    for (repo, mut files) in about {
        files.truncate(MOST_FILES_IN_AN_EVENT);
        let event = Event::now(what.clone())
            .about(files)
            .in_task(&run.session, Some(run.task.clone()));
        if let Err(error) = learner::record(daemon, Some(&repo), event) {
            tracing::warn!(%error, "can't save how your guess went");
        }
    }
}

fn most_changed(changes: &[Change]) -> Vec<String> {
    let mut changes: Vec<&Change> = changes.iter().collect();
    let lines = |change: &Change| change.added.saturating_add(change.removed);
    changes.sort_by_key(|change| std::cmp::Reverse(lines(change)));
    changes.truncate(MOST_FILES_IN_AN_EVENT);
    changes.iter().map(|change| change.path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use tako_protocol::arm::ArmId;
    use tako_protocol::worktree::FileStatus;

    use super::*;
    use crate::git::changes::Modes;

    fn repo(name: &str) -> RepoId {
        RepoId(format!("github.com/example/{name}"))
    }

    fn change(path: &str, added: u32) -> Change {
        Change {
            path: path.to_string(),
            old_path: None,
            status: FileStatus::Modified,
            added,
            removed: 0,
            modes: Modes::default(),
            submodule_commit: None,
        }
    }

    fn picked(paths: &[&str]) -> Guess {
        let file = |path: &&str| GuessedFile {
            repo: repo("api"),
            path: path.to_string(),
        };
        let files = paths.iter().map(file).collect();
        asked(GuessState::Guessed {
            answer: GuessAnswer::Files { files },
            confidence: Confidence::FairlySure,
        })
    }

    fn asked(state: GuessState) -> Guess {
        Guess {
            question: "Which files will this touch?".to_string(),
            answer_with: AnswerWith::Files,
            state,
            seconds: 12,
            arms_before: Vec::new(),
            found_by: None,
        }
    }

    fn compared(guess: &Guess, changed: &[&str]) -> Compare {
        let changes = changed.iter().map(|path| change(path, 1)).collect();
        let writer = Author {
            name: "Writer".to_string(),
            arm: ArmId("writer-1".to_string()),
        };
        by_rule(guess, writer, &Changes::from([(repo("api"), changes)]))
    }

    #[test]
    fn your_files_are_checked_against_the_ones_that_changed() {
        let both = compared(&picked(&["a.ts", "b.ts"]), &["a.ts", "b.ts"]);
        assert_eq!(both.outcome(), CompareOutcome::Right);
        assert_eq!(both.why, "2 files changed. You named all of them.");
        let some = compared(&picked(&["a.ts", "c.ts"]), &["a.ts", "b.ts"]);
        assert_eq!(some.outcome(), CompareOutcome::Close);
        assert_eq!(some.why, "2 files changed. You named 1 of them.");
        let none = compared(&picked(&["c.ts"]), &["a.ts"]);
        assert_eq!(none.outcome(), CompareOutcome::Surprise);
        assert_eq!(none.why, "1 file changed. You named none of them.");
    }

    #[test]
    fn a_gap_shows_the_result_and_is_no_wrong_answer() {
        let guess = asked(GuessState::Gap);
        let gap = compared(&guess, &["a.ts"]);
        assert_eq!(gap.outcome(), CompareOutcome::Gap);
        assert_eq!(gap.why, "1 file changed.");
        assert_eq!(gap.surprises(), 1);
        assert!(matches!(
            what_happened(Question::Guess, &guess, &gap, Ability::Reading),
            What::Gap { seconds: 12, .. }
        ));
    }

    #[test]
    fn an_event_names_the_files_with_the_most_changed_lines() {
        let changes: Vec<Change> = (0..12).map(|at| change(&format!("{at}.ts"), at)).collect();
        let named = most_changed(&changes);
        assert_eq!(named.len(), 10);
        assert_eq!((named[0].as_str(), named[9].as_str()), ("11.ts", "2.ts"));
    }
}
