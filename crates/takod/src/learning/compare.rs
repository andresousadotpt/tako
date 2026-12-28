use std::collections::BTreeMap;
use std::sync::Arc;

use tako_protocol::guess::{Guess, GuessAnswer, GuessState, GuessedFile};
use tako_protocol::learner::{Ability, Question};
use tako_protocol::storage::RepoId;
use tako_protocol::task::{
    Author, Compare, CompareId, CompareOutcome, CompareState, Confidence, GuessPart, ResultPart,
    Task,
};
use tako_protocol::types::SessionId;

use super::guess::COMPARE;
use super::of_run::AsksYou;
use crate::daemon::Daemon;
use crate::git::changes::Change;
use crate::learner::events::{Answer, Event, Outcome, What};
use crate::loops::changes;
use crate::loops::record::{RunArm, TaskRun};
use crate::loops::run::RunState;
use crate::{learner, tasks};

const MOST_FILES_IN_AN_EVENT: usize = 10;

type Changes = BTreeMap<RepoId, Vec<Change>>;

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
    if changed.values().all(Vec::is_empty) {
        return;
    }
    let what = match ended {
        Ended::Owed { debt } => What::Skipped {
            question: Question::Guess,
            debt,
        },
        Ended::Asked { guess, by } => {
            let compare = compare(&guess, by, &changed);
            let what = what_happened(&guess, &compare);
            if let Err(error) = tasks::add_compare(daemon, session, &run.task, compare) {
                tracing::warn!(
                    error = error.message,
                    "can't show your guess and the result"
                );
                return;
            }
            what
        }
    };
    save(daemon, &run, &what, &changed);
}

enum Ended {
    Asked { guess: Guess, by: Author },
    Owed { debt: String },
}

impl Ended {
    fn of(run: &TaskRun, task: &Task) -> Option<Ended> {
        let debt = format!("{}-{}-guess", run.session, run.task.0);
        match &task.guess {
            Some(guess) => match guess.state {
                GuessState::Open => None,
                GuessState::Peeked => Some(Ended::Owed { debt }),
                GuessState::Guessed { .. } | GuessState::Gap => Some(Ended::Asked {
                    guess: guess.clone(),
                    by: who_did_it(run)?,
                }),
            },
            None => {
                let asks = run.learning.asks_for_a_guess(&run.for_task.found);
                (asks == AsksYou::NotButOwed).then_some(Ended::Owed { debt })
            }
        }
    }
}

fn who_did_it(run: &TaskRun) -> Option<Author> {
    let writer = run.arms.iter().find(|arm| arm.may_edit);
    let RunArm {
        arm, shown_name, ..
    } = writer.or(run.arms.last())?;
    Some(Author {
        name: shown_name.clone(),
        arm: arm.clone(),
    })
}

fn compare(guess: &Guess, by: Author, changed: &Changes) -> Compare {
    let (picked, confidence): (&[GuessedFile], Option<Confidence>) = match &guess.state {
        GuessState::Guessed {
            answer: GuessAnswer::Files { files },
            confidence,
        } => (files, Some(*confidence)),
        _ => (&[], None),
    };
    let touched: Vec<GuessedFile> = changed
        .iter()
        .flat_map(|(repo, changes)| {
            changes.iter().map(|change| GuessedFile {
                repo: repo.clone(),
                path: change.path.clone(),
            })
        })
        .collect();
    let has_more_repos = changed.len() > 1;
    let named = |file: &GuessedFile| {
        let repo = file.repo.0.rsplit('/').next().unwrap_or_default();
        if has_more_repos {
            format!("{repo}: {}", file.path)
        } else {
            file.path.clone()
        }
    };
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
    }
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

fn what_happened(guess: &Guess, compare: &Compare) -> What {
    let (question, ability, seconds) = (Question::Guess, Ability::Reading, guess.seconds);
    let outcome = match compare.outcome() {
        CompareOutcome::Right => Outcome::Right,
        CompareOutcome::Close => Outcome::Close,
        CompareOutcome::Surprise => Outcome::Wrong,
        CompareOutcome::Gap => {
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

fn save(daemon: &Arc<Daemon>, run: &TaskRun, what: &What, changed: &Changes) {
    for (repo, changes) in changed.iter().filter(|(_, changes)| !changes.is_empty()) {
        let event = Event::now(what.clone())
            .about(most_changed(changes))
            .in_task(&run.session, Some(run.task.clone()));
        if let Err(error) = learner::record(daemon, Some(repo), event) {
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
    use tako_protocol::guess::AnswerWith;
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
        }
    }

    fn compared(guess: &Guess, changed: &[&str]) -> Compare {
        let changes = changed.iter().map(|path| change(path, 1)).collect();
        let writer = Author {
            name: "Writer".to_string(),
            arm: ArmId("writer-1".to_string()),
        };
        compare(guess, writer, &Changes::from([(repo("api"), changes)]))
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
            what_happened(&guess, &gap),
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
