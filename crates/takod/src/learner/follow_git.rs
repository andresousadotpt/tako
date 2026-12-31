use std::io;
use std::path::Path;

use tako_protocol::storage::RepoId;
use tako_protocol::worktree::FileStatus;
use time::OffsetDateTime;

use super::events::{Event, What};
use super::lines::Lines;
use super::log::Log;
use super::tags::{self, Tagged};
use super::{Learner, locked};
use crate::git::changes::{self, Change};
use crate::git::{Git, GitError};

const TIME_OF: [&str; 3] = ["show", "--no-patch", "--format=%ct"];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Move {
    from: String,
    to: String,
}

pub struct NewCommit<'a> {
    pub git: &'a Git,
    pub folder: &'a Path,
    pub lines: &'a Lines,
    pub last_counted: Option<String>,
    pub known_secrets: &'a [String],
}

impl Learner {
    pub fn follow_git(&self, repo: &RepoId, new: &NewCommit) -> io::Result<bool> {
        let Some(commit) = &new.lines.commit else {
            return Ok(false);
        };
        let _one_at_a_time = locked(&self.writing);
        let mut tagged = tags::read(&self.home, repo)?;
        if tagged.commit.as_ref() == Some(commit) || self.knows_nothing_about(repo, &tagged) {
            return Ok(false);
        }
        let before = tagged.commit.replace(commit.clone());
        let read = |before: String| read_changes(new, &before, commit);
        let (changes, committed_at) = before
            .or_else(|| new.last_counted.clone())
            .map(read)
            .transpose()
            .unwrap_or_else(|error| {
                tracing::info!(%repo, %error, "can't follow a repo from its last commit");
                None
            })
            .unwrap_or((Vec::new(), OffsetDateTime::UNIX_EPOCH));
        let moves = in_a_safe_order(moves_in(&changes));
        rename_tags(&mut tagged, &moves);
        let events = {
            let mut logs = self.logs();
            events_of(
                logs.of_repo(repo),
                &moves,
                &changes,
                new.lines,
                committed_at,
            )
        };
        let has_news = !events.is_empty() || !moves.is_empty();
        for event in events {
            self.append(Some(repo), event.without_secrets(new.known_secrets))?;
        }
        self.write_areas(repo, &tagged)?;
        Ok(has_news)
    }
}

fn read_changes(
    new: &NewCommit,
    before: &str,
    commit: &str,
) -> Result<(Vec<Change>, OffsetDateTime), GitError> {
    let changes = changes::between(new.git, new.folder, before, commit)?;
    let time = new
        .git
        .read_line(new.folder, &[&TIME_OF[..], &[commit]].concat())?;
    let seconds = time.parse().unwrap_or_default();
    let committed_at = OffsetDateTime::from_unix_timestamp(seconds);
    Ok((changes, committed_at.unwrap_or(OffsetDateTime::UNIX_EPOCH)))
}

fn moves_in(changes: &[Change]) -> Vec<Move> {
    let renamed = changes
        .iter()
        .filter(|change| change.status == FileStatus::Renamed);
    renamed
        .filter_map(|change| {
            Some(Move {
                from: change.old_path.clone()?,
                to: change.path.clone(),
            })
        })
        .collect()
}

fn in_a_safe_order(mut moves: Vec<Move>) -> Vec<Move> {
    let mut ordered = Vec::with_capacity(moves.len());
    let goes_to_a_free_name = |all: &[Move]| {
        (0..all.len()).find(|own| all.iter().all(|other| other.from != all[*own].to))
    };
    while let Some(next) = goes_to_a_free_name(&moves) {
        ordered.push(moves.swap_remove(next));
    }
    ordered.append(&mut moves);
    ordered
}

fn rename_tags(tagged: &mut Tagged, moves: &[Move]) {
    for own in moves {
        if let Some(concepts) = tagged.files.remove(&own.from) {
            tagged.files.insert(own.to.clone(), concepts);
        }
    }
}

fn events_of(
    log: &Log,
    moves: &[Move],
    changes: &[Change],
    lines: &Lines,
    committed_at: OffsetDateTime,
) -> Vec<Event> {
    let moved = moves
        .iter()
        .filter(|own| log.has_file(&own.from))
        .map(|own| {
            let to = own.to.clone();
            Event::now(What::Moved { to }).about(vec![own.from.clone()])
        });
    let mut events: Vec<Event> = moved.collect();
    let rewritten = changes.iter().filter(|change| {
        let file = change.path_in_the_base();
        log.has_file(file)
            && lost_more_than_half(change, lines)
            && !log.saw_a_rewrite_since(file, committed_at)
    });
    let rewritten: Vec<String> = rewritten.map(|change| change.path.clone()).collect();
    if !rewritten.is_empty() {
        events.push(Event::now(What::Changed).about(rewritten));
    }
    events
}

fn lost_more_than_half(change: &Change, lines: &Lines) -> bool {
    let Some(now) = lines.of(&change.path) else {
        return false;
    };
    let before = now
        .saturating_add(change.removed)
        .saturating_sub(change.added);
    change.removed > before / 2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::test_repo::{self, TestRepo};
    use crate::learner::events::Outcome;
    use crate::learner::level::Standing;
    use crate::learner::tags::NewTag;
    use crate::learner::test_events::{Story, sure};

    struct Setup {
        home: tempfile::TempDir,
        learner: Learner,
        repo: TestRepo,
    }

    fn id() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    fn text(word: &str, lines: usize) -> String {
        (0..lines).map(|line| format!("{word} {line}\n")).collect()
    }

    impl Setup {
        fn new() -> Setup {
            let home = tempfile::tempdir().unwrap();
            let repo = TestRepo::new();
            repo.write("src/a.ts", text("one", 20));
            repo.write("src/b.ts", text("two", 20));
            repo.commit("First");
            let learner = Learner::new(home.path());
            Setup {
                home,
                learner,
                repo,
            }
        }

        fn you_know(&self, file: &str) {
            let story = (0..4).fold(
                Story::starts(OffsetDateTime::now_utc()).in_files(&[file]),
                |story, _| story.next_task().then(sure(Outcome::Right)),
            );
            for happened in story.events {
                self.learner.append(Some(&id()), happened.event).unwrap();
            }
        }

        fn follow(&self) -> bool {
            self.follow_since(None)
        }

        fn follow_since(&self, last_counted: Option<String>) -> bool {
            let git = test_repo::git();
            let folder = self.repo.path();
            let lines = Lines::in_git(&git, folder, Lines::default()).unwrap();
            let new = NewCommit {
                git: &git,
                folder,
                lines: &lines,
                last_counted,
                known_secrets: &[],
            };
            self.learner.follow_git(&id(), &new).unwrap()
        }

        fn standing(&self, file: &str) -> Standing {
            let mut logs = self.learner.logs();
            Standing::of(&logs.of_repo(&id()).of_file(file))
        }

        fn tag(&self, name: &str, file: &str) {
            let new = NewTag {
                name: name.to_string(),
                about: String::new(),
                files: vec![(id(), file.to_string())],
            };
            self.learner.tag(&new).unwrap();
        }

        fn rename(&self, from: &str, to: &str) {
            self.repo.git(&["mv", from, to]);
        }

        fn is_due(&self, file: &str) -> bool {
            let soon = OffsetDateTime::now_utc() + time::Duration::minutes(1);
            self.standing(file).check_is_due(soon)
        }
    }

    #[test]
    fn a_moved_file_takes_its_level_and_its_concepts_along() {
        let setup = Setup::new();
        setup.you_know("src/a.ts");
        setup.tag("retries", "src/a.ts");
        setup.tag("queues", "src/b.ts");
        assert!(!setup.follow());
        setup.rename("src/a.ts", "a.ts");
        setup.rename("src/b.ts", "b.ts");
        setup.repo.commit("Move");
        assert!(setup.follow());
        assert!(!setup.follow());
        assert_eq!(setup.standing("a.ts").level, 4);
        assert_eq!(setup.standing("src/a.ts").level, 0);
        assert_eq!(setup.learner.concepts_of(&id(), "a.ts"), ["retries"]);
        assert_eq!(setup.learner.concepts_of(&id(), "b.ts"), ["queues"]);
        let again = Learner::new(setup.home.path());
        assert_eq!(again.concepts_of(&id(), "a.ts"), ["retries"]);
    }

    #[test]
    fn a_file_rewritten_by_more_than_half_is_checked_again() {
        let setup = Setup::new();
        setup.you_know("src/a.ts");
        setup.you_know("src/b.ts");
        setup.follow();
        setup.repo.write("src/a.ts", text("new", 25));
        setup
            .repo
            .write("src/b.ts", format!("{}// one\n", text("two", 20)));
        setup.repo.commit("Rewrite");
        assert!(setup.follow());
        assert_eq!(
            (setup.is_due("src/a.ts"), setup.is_due("src/b.ts")),
            (true, false)
        );
        assert_eq!(setup.standing("src/a.ts").level, 4);
    }

    #[test]
    fn going_back_and_forth_between_branches_asks_only_once() {
        let setup = Setup::new();
        setup.you_know("src/a.ts");
        setup.follow();
        setup.repo.git(&["switch", "-q", "-c", "rewrite"]);
        setup.repo.write("src/a.ts", text("new", 25));
        setup.repo.commit("Rewrite");
        assert!(setup.follow());
        setup.you_know("src/a.ts");
        for branch in ["main", "rewrite", "main"] {
            setup.repo.git(&["switch", "-q", branch]);
            assert!(!setup.follow(), "{branch}");
        }
        assert!(!setup.is_due("src/a.ts"));
    }

    #[test]
    fn a_repo_you_know_nothing_about_gets_no_file() {
        let setup = Setup::new();
        assert!(!setup.follow());
        assert!(!setup.home.path().join("repos").exists());
    }

    #[test]
    fn the_first_file_you_learn_can_move_before_tako_looks_again() {
        let setup = Setup::new();
        let git = test_repo::git();
        let counted = Lines::in_git(&git, setup.repo.path(), Lines::default()).unwrap();
        assert!(!setup.follow());
        setup.you_know("src/a.ts");
        setup.rename("src/a.ts", "a.ts");
        setup.repo.commit("Move");
        assert!(setup.follow_since(counted.commit));
        assert_eq!(setup.standing("a.ts").level, 4);
    }

    #[test]
    fn a_name_that_moves_on_goes_before_the_one_that_takes_its_place() {
        let own = |from: &str, to: &str| Move {
            from: from.to_string(),
            to: to.to_string(),
        };
        let moves = vec![own("a", "b"), own("b", "c"), own("c", "d")];
        let ordered = in_a_safe_order(moves);
        assert_eq!(ordered, [own("c", "d"), own("b", "c"), own("a", "b")]);
        let swapped = vec![own("a", "b"), own("b", "a")];
        assert_eq!(in_a_safe_order(swapped).len(), 2);
    }
}
