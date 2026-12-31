use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use jiff::civil::Date;
use tako_protocol::storage::{FileError, RepoId};

use super::days::Known;
use super::item::Item;
use super::ready::{Now, Turn};
use super::reviews::{Review, ReviewLog};
use super::shelf::{self, Named, OnTheShelf, PRACTICE, Shelf};
use crate::repos_with::repos_with;

pub struct Practice {
    home: PathBuf,
    logs: Mutex<BTreeMap<Option<RepoId>, ReviewLog>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    pub repo: Option<RepoId>,
    pub name: String,
    pub path: PathBuf,
    pub item: Item,
    pub turn: Turn,
    pub command: Option<String>,
}

#[derive(Debug, Default)]
pub struct Queue {
    pub ready: Vec<Waiting>,
    pub next: Option<Date>,
    pub broken: Vec<FileError>,
}

impl Practice {
    pub fn new(home: &Path) -> Practice {
        Practice {
            home: home.to_path_buf(),
            logs: Mutex::default(),
        }
    }

    fn logs(&self) -> MutexGuard<'_, BTreeMap<Option<RepoId>, ReviewLog>> {
        self.logs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn queue(&self, now: &Now) -> io::Result<Queue> {
        let repos = repos_with(PRACTICE, &self.home).into_iter().map(Some);
        let mut logs = self.logs();
        let mut waiting = Vec::new();
        let mut queue = Queue::default();
        for repo in repos.chain([None]) {
            let log = logs
                .entry(repo.clone())
                .or_insert_with(|| ReviewLog::of(&self.home, repo.as_ref()));
            log.read_again();
            for own in Shelf::of(&self.home, repo.as_ref()).all()? {
                match waiting_one(repo.as_ref(), own, log, now) {
                    Ok(own) => waiting.extend(own),
                    Err(error) => queue.broken.push(error),
                }
            }
        }
        let left = now.left_today(logs.values().flat_map(ReviewLog::all));
        let (mut ready, later): (Vec<_>, Vec<_>) =
            waiting.into_iter().partition(|own| own.turn.is_ready(now));
        ready.sort_by(|one, other| one.turn.comes_before(&other.turn));
        let has_more = ready.len() > left;
        ready.truncate(left);
        for own in &mut ready {
            let shelf = Shelf::of(&self.home, own.repo.as_ref());
            let test = shelf.proven_tests().that_can_run(&own.name, &own.item);
            own.command = test.map(|test| test.command);
        }
        let first_later = later.iter().map(|own| own.turn.due).min();
        queue.next = if has_more {
            now.today().tomorrow().ok()
        } else {
            first_later
        };
        queue.ready = ready;
        Ok(queue)
    }

    pub fn known(&self, repo: Option<&RepoId>, own: &Named, now: &Now) -> Option<Known> {
        let mut logs = self.logs();
        let log = logs
            .entry(repo.cloned())
            .or_insert_with(|| ReviewLog::of(&self.home, repo));
        log.read_again();
        let reviews = log.since(&own.name, own.item.made_at());
        Known::after(reviews, now.zone).unwrap_or_default()
    }

    pub fn review(&self, repo: Option<&RepoId>, review: Review) -> io::Result<()> {
        let mut logs = self.logs();
        let log = logs
            .entry(repo.cloned())
            .or_insert_with(|| ReviewLog::of(&self.home, repo));
        log.append(review)
    }
}

fn waiting_one(
    repo: Option<&RepoId>,
    own: OnTheShelf,
    log: &ReviewLog,
    now: &Now,
) -> Result<Option<Waiting>, FileError> {
    let OnTheShelf { path, item } = own;
    let item = item?;
    let name = shelf::name_of(&path);
    let made = item.made_at();
    let turn = Turn::of(&item, made, log.since(&name, made), now);
    Ok(turn.map(|turn| Waiting {
        repo: repo.cloned(),
        name,
        path,
        item,
        turn,
        command: None,
    }))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Instant;

    use jiff::tz::TimeZone;

    use super::super::item::{Source, samples::why_a_key};
    use super::super::ready::Drills;
    use super::super::reviews::Rating;
    use super::super::source_lines::SourceLines;
    use super::*;

    static ZONE: TimeZone = TimeZone::UTC;

    fn now(day: &str) -> Now<'static> {
        Now {
            at: format!("{day}T12:00:00Z").parse().unwrap(),
            zone: &ZONE,
            drills: Drills::Off,
        }
    }

    fn repo(name: &str) -> RepoId {
        RepoId(format!("github.com/acme/{name}"))
    }

    fn put(home: &Path, repo: Option<&RepoId>, question: &str) -> String {
        let lines = SourceLines::new("client.ts", "1-2".parse().unwrap(), "send(key)");
        let item = Item {
            question: question.to_string(),
            ..why_a_key(Source::Code(lines))
        };
        let path = Shelf::of(home, repo).put(&item).unwrap();
        path.file_stem().unwrap().to_string_lossy().into_owned()
    }

    fn review(item: &str, day: &str) -> Review {
        Review {
            at: format!("{day}T10:00:00Z").parse().unwrap(),
            item: item.to_string(),
            rating: Rating::Good,
            seconds: 4,
            arms_worked: None,
        }
    }

    fn questions(queue: &Queue) -> Vec<&str> {
        let ready = queue.ready.iter();
        ready.map(|own| own.item.question.as_str()).collect()
    }

    #[test]
    fn the_queue_holds_the_items_of_every_repo() {
        let home = tempfile::tempdir().unwrap();
        let practice = Practice::new(home.path());
        let empty = practice.queue(&now("2026-12-30")).unwrap();
        assert_eq!((questions(&empty), empty.next), (vec![], None));
        let api = repo("api");
        let why = put(home.path(), Some(&api), "Why?");
        put(home.path(), Some(&repo("practice")), "How?");
        put(home.path(), None, "What is OAuth?");
        let waits = practice.queue(&now("2026-12-28")).unwrap();
        assert_eq!(questions(&waits), Vec::<&str>::new());
        assert_eq!(waits.next.unwrap().to_string(), "2026-12-30");
        let ready = practice.queue(&now("2026-12-30")).unwrap();
        assert_eq!(questions(&ready), ["Why?", "How?", "What is OAuth?"]);
        practice
            .review(Some(&api), review(&why, "2026-12-30"))
            .unwrap();
        let left = practice.queue(&now("2026-12-30")).unwrap();
        assert_eq!(questions(&left), ["How?", "What is OAuth?"]);
        assert_eq!(left.next.unwrap().to_string(), "2027-01-04");
    }

    #[test]
    fn what_goes_over_the_limit_of_a_day_waits_for_tomorrow() {
        let home = tempfile::tempdir().unwrap();
        for number in 0..25 {
            put(home.path(), None, &format!("Question {number}?"));
        }
        let practice = Practice::new(home.path());
        let queue = practice.queue(&now("2027-01-02")).unwrap();
        assert_eq!(queue.ready.len(), 20);
        assert_eq!(queue.next.unwrap().to_string(), "2027-01-03");
    }

    #[test]
    fn a_broken_file_shows_and_the_others_stay() {
        let home = tempfile::tempdir().unwrap();
        put(home.path(), None, "Why?");
        fs::write(home.path().join("practice/broken.md"), "Why?\n").unwrap();
        let queue = Practice::new(home.path())
            .queue(&now("2026-12-30"))
            .unwrap();
        assert_eq!((queue.ready.len(), queue.broken.len()), (1, 1));
    }

    #[test]
    #[ignore = "measures the speed: run it in a release build"]
    fn a_thousand_items_and_ten_thousand_reviews() {
        let home = tempfile::tempdir().unwrap();
        let practice = Practice::new(home.path());
        for number in 0..1000 {
            let name = put(home.path(), None, &format!("Question {number}?"));
            for day in 10..20 {
                let review = review(&name, &format!("2027-01-{day}"));
                practice.review(None, review).unwrap();
            }
        }
        let now = now("2027-06-01");
        for round in 0..3 {
            let started = Instant::now();
            let ready = practice.queue(&now).unwrap().ready.len();
            println!("round {round}: {ready} ready in {:?}", started.elapsed());
        }
    }
}
