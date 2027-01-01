use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use jiff::civil::Date;
use tako_protocol::learning_session::Topic;
use tako_protocol::practice::ItemRef;
use tako_protocol::storage::{FileError, RepoId};

use super::about::AboutATopic;
use super::aim::aim;
use super::days::Known;
use super::item::{Item, ItemState};
use super::offer::{LastOffer, MOST_IN_A_ROUND};
use super::quick::{self, Fitting};
use super::ready::{Now, Turn};
use super::reviews::{AskedIn, Review, ReviewLog};
use super::shelf::{self, Named, OnTheShelf, PRACTICE, Shelf};
use crate::learner::concepts::Concepts;
use crate::repos_with::repos_with;

pub struct Practice {
    home: PathBuf,
    logs: Mutex<Logs>,
    last_offer: LastOffer,
}

type Logs = BTreeMap<Option<RepoId>, ReviewLog>;

#[derive(Default)]
struct Items {
    waiting: Vec<Waiting>,
    broken: Vec<FileError>,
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

#[derive(Debug)]
pub struct Queue {
    pub ready: Vec<Waiting>,
    pub next: Option<Date>,
    pub broken: Vec<FileError>,
}

#[derive(Debug)]
pub struct ForASession {
    pub too_hard: Vec<Waiting>,
    pub from_other_areas: Vec<Waiting>,
    pub left_today: usize,
}

impl Practice {
    pub fn new(home: &Path) -> Practice {
        Practice {
            home: home.to_path_buf(),
            logs: Mutex::default(),
            last_offer: LastOffer::of(home),
        }
    }

    fn logs(&self) -> MutexGuard<'_, Logs> {
        self.logs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn every_item(&self, logs: &mut Logs, now: &Now) -> io::Result<Items> {
        let mut items = Items::default();
        for repo in self.repos_with_items() {
            let log = logs
                .entry(repo.clone())
                .or_insert_with(|| ReviewLog::of(&self.home, repo.as_ref()));
            log.read_again();
            for own in Shelf::of(&self.home, repo.as_ref()).all()? {
                match waiting_one(repo.as_ref(), own, log, now) {
                    Ok(own) => items.waiting.extend(own),
                    Err(error) => items.broken.push(error),
                }
            }
        }
        Ok(items)
    }

    pub fn quick_item(&self, now: &Now, seen: &[ItemRef]) -> io::Result<Option<Waiting>> {
        let mut logs = self.logs();
        let fitting = self.fitting(&mut logs, now, seen)?;
        let of_flash_rounds = |review: &&Review| review.asked_in == Some(AskedIn::FlashRound);
        let reviews = logs.values().flat_map(ReviewLog::all);
        let mut answers: Vec<&Review> = reviews.filter(of_flash_rounds).collect();
        answers.sort_by_key(|review| Reverse(review.at));
        let aim = aim(answers.into_iter().map(|review| review.rating));
        Ok(quick::closest_to(aim, fitting))
    }

    pub fn offer(&self, now: &Now, seen: &[ItemRef]) -> io::Result<usize> {
        let mut logs = self.logs();
        if !self.last_offer.is_long_ago(now.at)? {
            return Ok(0);
        }
        let fitting = self.fitting(&mut logs, now, seen)?.len();
        let left = now.left_today(logs.values().flat_map(ReviewLog::all));
        let items = fitting.min(left).min(MOST_IN_A_ROUND);
        if items > 0 {
            self.last_offer.is_now(now.at)?;
        }
        Ok(items)
    }

    fn fitting(&self, logs: &mut Logs, now: &Now, seen: &[ItemRef]) -> io::Result<Vec<Fitting>> {
        let items = self.every_item(logs, now)?;
        if now.left_today(logs.values().flat_map(ReviewLog::all)) == 0 {
            return Ok(Vec::new());
        }
        let waiting = items.waiting.into_iter();
        Ok(waiting
            .filter_map(|own| Fitting::of(own, now, seen))
            .collect())
    }

    pub fn queue(&self, now: &Now) -> io::Result<Queue> {
        let mut logs = self.logs();
        let Items { waiting, broken } = self.every_item(&mut logs, now)?;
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
        let next = if has_more {
            now.today().tomorrow().ok()
        } else {
            first_later
        };
        Ok(Queue {
            ready,
            next,
            broken,
        })
    }

    pub fn for_a_session(&self, now: &Now, topic: &Topic) -> io::Result<ForASession> {
        let concepts = Concepts::read_or_none(&self.home);
        let about = AboutATopic::of(topic, &concepts);
        let mut logs = self.logs();
        let items = self.every_item(&mut logs, now)?;
        let (mut ready, _): (Vec<_>, Vec<_>) = items
            .waiting
            .into_iter()
            .partition(|own| own.turn.is_ready(now) && own.item.is_active());
        ready.retain(|own| !about.has(own.repo.as_ref(), &own.item));
        ready.sort_by(|one, other| one.turn.comes_before(&other.turn));
        let mut too_hard = Vec::new();
        for repo in self.repos_with_items() {
            let Some(log) = logs.get(&repo) else {
                continue;
            };
            for mut own in Shelf::of(&self.home, repo.as_ref()).all()? {
                let waits_for_this = |item: &Item| {
                    item.head.state == Some(ItemState::Later) && about.has(repo.as_ref(), item)
                };
                let Some(item) = own.item.as_mut().ok().filter(|item| waits_for_this(item)) else {
                    continue;
                };
                item.head.state = None;
                too_hard.extend(waiting_one(repo.as_ref(), own, log, now).ok().flatten());
            }
        }
        let left_today = now.left_today(logs.values().flat_map(ReviewLog::all));
        Ok(ForASession {
            too_hard,
            from_other_areas: ready,
            left_today,
        })
    }

    fn repos_with_items(&self) -> impl Iterator<Item = Option<RepoId>> {
        let repos = repos_with(PRACTICE, &self.home).into_iter().map(Some);
        repos.chain([None])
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
            asked_in: None,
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
    fn a_learning_session_gets_what_was_too_hard_and_what_is_due_elsewhere() {
        let home = tempfile::tempdir().unwrap();
        let practice = Practice::new(home.path());
        let (api, web) = (repo("api"), repo("web"));
        let too_hard = |repo: &RepoId, question: &str| {
            let name = put(home.path(), Some(repo), question);
            let shelf = Shelf::of(home.path(), Some(repo));
            let mut own = shelf.named(&name).unwrap().unwrap();
            own.item.head.state = Some(ItemState::Later);
            shelf.replace(&own.path, &own.item).unwrap();
        };
        too_hard(&api, "Too hard here?");
        too_hard(&web, "Too hard elsewhere?");
        put(home.path(), Some(&api), "Due here?");
        put(home.path(), Some(&web), "Due elsewhere?");
        let topic = Topic {
            name: "How a retry works".to_string(),
            repo: Some(api.clone()),
            files: vec!["client.ts".to_string()],
            concepts: Vec::new(),
        };
        let found = practice.for_a_session(&now("2027-01-02"), &topic).unwrap();
        let names = |items: &[Waiting]| -> Vec<String> {
            let items = items.iter();
            items.map(|own| own.item.question.clone()).collect()
        };
        assert_eq!(names(&found.too_hard), ["Too hard here?"]);
        assert_eq!(names(&found.from_other_areas), ["Due elsewhere?"]);
        assert_eq!(found.left_today, 20);
    }

    fn answer(practice: &Practice, name: &str, day: &str, rating: Rating) {
        let review = Review {
            rating,
            ..review(name, day)
        };
        practice.review(None, review).unwrap();
    }

    fn quick(practice: &Practice, day: &str, seen: &[ItemRef]) -> Option<String> {
        let next = practice.quick_item(&now(day), seen).unwrap();
        next.map(|own| own.name)
    }

    #[test]
    fn a_flash_round_asks_only_what_you_have_answered_and_may_still_know() {
        let home = tempfile::tempdir().unwrap();
        let practice = Practice::new(home.path());
        for number in 0..25 {
            let hard = put(home.path(), None, &format!("Hard {number}?"));
            answer(&practice, &hard, "2027-01-06", Rating::Again);
        }
        put(home.path(), None, "New?");
        assert_eq!(quick(&practice, "2027-01-07", &[]), None);
        let known = put(home.path(), None, "Known?");
        answer(&practice, &known, "2027-01-01", Rating::Good);
        assert_eq!(quick(&practice, "2027-01-05", &[]), None);
        assert_eq!(quick(&practice, "2027-01-07", &[]), Some(known.clone()));
        let seen = ItemRef {
            repo: None,
            name: known,
        };
        assert_eq!(quick(&practice, "2027-01-07", &[seen]), None);
    }

    #[test]
    fn a_flash_round_stops_at_the_limit_of_a_day() {
        let home = tempfile::tempdir().unwrap();
        let practice = Practice::new(home.path());
        let known = put(home.path(), None, "Known?");
        answer(&practice, &known, "2027-01-01", Rating::Good);
        for _ in 0..19 {
            answer(&practice, "another", "2027-01-07", Rating::Good);
        }
        assert_eq!(quick(&practice, "2027-01-07", &[]), Some(known));
        answer(&practice, "another", "2027-01-07", Rating::Good);
        assert_eq!(quick(&practice, "2027-01-07", &[]), None);
    }

    #[test]
    fn an_offer_has_three_items_at_most_and_comes_once_an_hour() {
        let home = tempfile::tempdir().unwrap();
        let practice = Practice::new(home.path());
        let offer = |day| practice.offer(&now(day), &[]).unwrap();
        assert_eq!(offer("2027-01-07"), 0);
        for number in 0..4 {
            let known = put(home.path(), None, &format!("Known {number}?"));
            answer(&practice, &known, "2027-01-01", Rating::Good);
        }
        assert_eq!(offer("2027-01-07"), 3);
        assert_eq!(offer("2027-01-07"), 0);
        for _ in 0..18 {
            answer(&practice, "another", "2027-01-08", Rating::Good);
        }
        assert_eq!(offer("2027-01-08"), 2);
    }

    #[test]
    fn two_misses_in_flash_rounds_bring_an_easier_item() {
        let home = tempfile::tempdir().unwrap();
        let practice = Practice::new(home.path());
        let [older, newer] = ["Older?", "Newer?"].map(|name| put(home.path(), None, name));
        answer(&practice, &older, "2027-01-09", Rating::Good);
        answer(&practice, &newer, "2027-01-12", Rating::Good);
        let miss = |asked_in| Review {
            rating: Rating::Again,
            asked_in,
            ..review("another", "2027-01-17")
        };
        for asked_in in [None, None] {
            practice.review(None, miss(asked_in)).unwrap();
        }
        assert_eq!(quick(&practice, "2027-01-18", &[]), Some(older));
        for _ in 0..2 {
            let missed = miss(Some(AskedIn::FlashRound));
            practice.review(None, missed).unwrap();
        }
        assert_eq!(quick(&practice, "2027-01-18", &[]), Some(newer));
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
            let started = Instant::now();
            let next = practice.quick_item(&now, &[]).unwrap().is_some();
            println!(
                "round {round}: a quick item: {next} in {:?}",
                started.elapsed()
            );
        }
    }
}
