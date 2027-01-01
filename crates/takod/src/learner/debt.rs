use std::collections::{BTreeMap, HashMap};

use tako_protocol::learner::{BlackBox, HowSkipped, LearnerDebtResult, Question, SkippedLearning};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use time::OffsetDateTime;

use super::Learner;
use super::events::{Event, OneSession};
use super::ledgers::{self, Skip};
use super::log::Log;
use crate::timestamp;

pub type SessionsMadeAt = HashMap<SessionId, Option<String>>;

pub struct OpenSkip {
    pub debt: String,
    pub question: Question,
    how: Option<HowSkipped>,
    pub at: OffsetDateTime,
    came_from: Option<(SessionId, Option<String>)>,
    pub parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub repo: Option<RepoId>,
    pub files: Vec<String>,
    pub concepts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoFile {
    pub repo: RepoId,
    pub path: String,
}

impl OpenSkip {
    fn of(skip: &Skip) -> OpenSkip {
        let session = skip.happened.event.of_session();
        OpenSkip {
            debt: skip.debt.to_string(),
            question: skip.question,
            how: skip.how,
            at: skip.happened.at,
            came_from: session.map(|own| (own.name.clone(), own.made_at.map(str::to_string))),
            parts: Vec::new(),
        }
    }

    pub fn files(&self) -> impl Iterator<Item = RepoFile> {
        self.parts.iter().flat_map(|part| {
            let of_the_repo = |repo: &RepoId| {
                let files = part.files.iter().map(|path| RepoFile {
                    repo: repo.clone(),
                    path: path.clone(),
                });
                files.collect::<Vec<_>>()
            };
            part.repo.as_ref().map(of_the_repo).unwrap_or_default()
        })
    }

    pub fn concepts(&self) -> impl Iterator<Item = &String> {
        self.parts.iter().flat_map(|part| &part.concepts)
    }

    pub fn session(&self, sessions: &SessionsMadeAt) -> Option<SessionId> {
        let (name, made_at) = self.came_from.as_ref()?;
        let session = OneSession {
            name,
            made_at: made_at.as_deref(),
        };
        still_there(session, sessions)
    }

    pub(super) fn shown(self, sessions: &SessionsMadeAt) -> Option<SkippedLearning> {
        let session = self.session(sessions);
        let first = self.parts.into_iter().next()?;
        Some(SkippedLearning {
            debt: self.debt,
            question: self.question,
            at: timestamp::of(self.at),
            repo: first.repo,
            files: first.files,
            concepts: first.concepts,
            session,
            how: self.how,
        })
    }
}

pub(super) fn still_there(session: OneSession, sessions: &SessionsMadeAt) -> Option<SessionId> {
    let made_at = sessions.get(session.name)?;
    (made_at.as_deref() == session.made_at).then(|| session.name.clone())
}

impl Learner {
    pub fn debt(&self, sessions: &SessionsMadeAt) -> LearnerDebtResult {
        let skipped = self.open_skips().into_iter();
        LearnerDebtResult {
            black_boxes: self.black_boxes(sessions),
            skipped: skipped.filter_map(|skip| skip.shown(sessions)).collect(),
        }
    }

    pub fn open_skips(&self) -> Vec<OpenSkip> {
        let logs = self.logs();
        let of_repos = logs.repos.iter().map(|(repo, log)| (Some(repo), log));
        let mut by_debt: BTreeMap<String, OpenSkip> = BTreeMap::new();
        for (repo, log) in of_repos.chain([(None, &logs.no_repo)]) {
            for skip in ledgers::open_skips(&log.everything()) {
                let shared = by_debt.entry(skip.debt.to_string());
                let shared = shared.or_insert_with(|| OpenSkip::of(&skip));
                shared.parts.push(part_in(log, repo, &skip));
            }
        }
        let mut skips: Vec<OpenSkip> = by_debt.into_values().collect();
        skips.sort_by_key(|skip| skip.at);
        skips
    }

    fn black_boxes(&self, sessions: &SessionsMadeAt) -> Vec<BlackBox> {
        let logs = self.logs();
        let mut boxes = Vec::new();
        for (repo, log) in &logs.repos {
            for file in log.files_in("") {
                let Some(unseen) = ledgers::unseen(&log.of_file(file)) else {
                    continue;
                };
                let own = BlackBox {
                    repo: repo.clone(),
                    path: file.to_string(),
                    times: unseen.times,
                    since: timestamp::of(unseen.since),
                    session: session_of(unseen.newest, sessions),
                    learning_off: unseen.learning_was_off(),
                };
                boxes.push((unseen.since, own));
            }
        }
        boxes.sort_by_key(|(since, _)| *since);
        boxes.into_iter().map(|(_, own)| own).collect()
    }
}

fn session_of(event: &Event, sessions: &SessionsMadeAt) -> Option<SessionId> {
    still_there(event.of_session()?, sessions)
}

fn part_in(log: &Log, repo: Option<&RepoId>, skip: &Skip) -> Part {
    Part {
        repo: repo.cloned(),
        files: log.files_now(skip.happened),
        concepts: skip.happened.event.concepts.clone(),
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::learner::events::{ShippedBy, What};
    use crate::learner::test_events::Story;

    const START: OffsetDateTime = datetime!(2026-01-05 09:00 UTC);
    const MADE: &str = "2026-01-05T08:00:00Z";

    fn repo(name: &str) -> RepoId {
        RepoId(format!("github.com/acme/{name}"))
    }

    fn learner(stories: &[(&str, &Story)]) -> (tempfile::TempDir, Learner) {
        let home = tempfile::tempdir().unwrap();
        let learner = Learner::new(home.path());
        for (name, story) in stories {
            for happened in &story.events {
                let event = happened.event.clone();
                learner.append(Some(&repo(name)), event).unwrap();
            }
        }
        (home, learner)
    }

    fn sessions(made_at: &str) -> SessionsMadeAt {
        let session = SessionId("api-1".to_string());
        SessionsMadeAt::from([(session, Some(made_at.to_string()))])
    }

    fn shipped(learning_off: bool) -> What {
        What::Shipped {
            lines: 9,
            by: ShippedBy::PullRequest,
            learning_off,
            arm: None,
        }
    }

    #[test]
    fn the_oldest_comes_first_and_a_skip_in_two_repos_shows_once() {
        let newer = Story::starts(START).after_days(2).skip("newer");
        let older = Story::starts(START).skip("older");
        let (_home, learner) = learner(&[("api", &newer), ("web", &older), ("api", &older)]);
        let skipped = learner.debt(&sessions(MADE)).skipped;
        let ids: Vec<_> = skipped.iter().map(|own| own.debt.as_str()).collect();
        assert_eq!(ids, ["older", "newer"]);
        assert_eq!(skipped[0].repo, Some(repo("api")));
        assert_eq!(learner.open_skips()[0].files().count(), 2);
    }

    #[test]
    fn a_session_counts_only_when_its_still_the_same_one() {
        let story = Story::starts(START).skip("one").then(shipped(false));
        let (_home, learner) = learner(&[("api", &story)]);
        let from = |sessions: &SessionsMadeAt| {
            let debt = learner.debt(sessions);
            (
                debt.skipped[0].session.is_some(),
                debt.black_boxes[0].session.is_some(),
            )
        };
        assert_eq!(from(&sessions(MADE)), (true, true));
        assert_eq!(from(&sessions("2026-03-01T08:00:00Z")), (false, false));
        assert_eq!(from(&SessionsMadeAt::new()), (false, false));
    }

    #[test]
    fn a_black_box_says_how_its_newest_change_shipped() {
        let story = Story::starts(START).then(shipped(false));
        let later = story.next_task().then(shipped(true));
        let (_home, learner) = learner(&[("api", &later)]);
        let own = &learner.debt(&sessions(MADE)).black_boxes[0];
        assert_eq!((own.times, own.learning_off), (2, true));
    }

    #[test]
    fn a_skip_follows_a_file_that_moved() {
        let story = Story::starts(START).in_files(&["old.ts"]).skip("one");
        let moved = story.then(What::Moved {
            to: "new.ts".to_string(),
        });
        let (_home, learner) = learner(&[("api", &moved)]);
        let skipped = learner.debt(&SessionsMadeAt::new()).skipped;
        assert_eq!(skipped[0].files, ["new.ts"]);
    }
}
