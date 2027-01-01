mod areas;
pub mod clear;
pub mod concept_lines;
pub mod concepts;
pub mod counter;
pub mod debt;
pub mod events;
mod folders;
pub mod follow_git;
pub mod graph;
pub mod imports;
mod ledgers;
mod level;
pub mod lines;
mod log;
mod logs;
pub mod map;
pub mod recent_repos;
pub mod reminder;
mod replay;
mod reset;
pub mod results;
pub mod shipped;
pub mod tags;
#[cfg(test)]
pub mod test_events;
pub mod to_learn;
pub mod unclear;

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::{env, io};

use tako_protocol::RpcError;
use tako_protocol::learner::{
    Area, LearnerAreaResult, LearnerChanged, LearnerReplayResult, SkillDial,
};
use tako_protocol::method;
use tako_protocol::session::with_a_tilde;
use tako_protocol::storage::RepoId;
use time::{Duration, OffsetDateTime};

use crate::daemon::Daemon;
use crate::error::without_code;
use crate::loops::record::TaskRun;
use crate::timestamp;
pub use reset::reset;

use concepts::{Concepts, Key};
use events::{Event, Happened, OneSession, What};
pub use level::{HIGHEST, KNOWN_FROM, Standing};
use logs::Logs;
use tags::NewTag;

pub const LEARNER_FOLDER: &str = "learner";
const RECENT: Duration = Duration::days(30);

pub struct Learner {
    home: PathBuf,
    logs: OnceLock<Mutex<Logs>>,
    writing: Mutex<()>,
    cant_save: Mutex<Option<String>>,
}

impl Learner {
    pub fn new(home: &Path) -> Learner {
        Learner {
            home: home.to_path_buf(),
            logs: OnceLock::new(),
            writing: Mutex::new(()),
            cant_save: Mutex::default(),
        }
    }

    pub fn read_the_logs(&self) {
        drop(self.logs());
    }

    fn logs(&self) -> MutexGuard<'_, Logs> {
        let read = || Mutex::new(Logs::read(&self.home));
        locked(self.logs.get_or_init(read))
    }

    fn append(&self, repo: Option<&RepoId>, event: Event) -> io::Result<()> {
        let happened = Happened::read(event).ok_or(io::ErrorKind::InvalidInput)?;
        let mut logs = self.logs();
        let saved = match repo {
            Some(repo) => logs.of_repo(repo).append(happened),
            None => logs.no_repo.append(happened),
        };
        *locked(&self.cant_save) = saved.as_ref().err().map(without_code);
        saved
    }

    fn cant_save(&self) -> Option<String> {
        locked(&self.cant_save).clone()
    }

    pub fn area(&self, area: &Area, now: OffsetDateTime) -> LearnerAreaResult {
        let mut logs = self.logs();
        match area {
            Area::Code { repo, path } => {
                let log = logs.of_repo(repo);
                let files = log.files_in(path);
                let each: Vec<_> = files.iter().map(|file| log.of_file(file)).collect();
                shown(&each, &log.of_files(&files), now)
            }
            Area::Concept { name } => {
                let keys = Concepts::read_or_none(&self.home).keys_of(name);
                let events = about(&logs, &keys);
                shown(std::slice::from_ref(&events), &events, now)
            }
        }
    }

    pub fn was_just_read(&self, repo: &RepoId, file: &str, session: OneSession) -> bool {
        let mut logs = self.logs();
        let events = logs.of_repo(repo).of_file(file);
        events.last().is_some_and(|newest| {
            newest.event.what == What::Read && newest.event.of_session() == Some(session)
        })
    }

    pub fn knows(&self, repos: &[RepoId], area: Option<&str>, now: OffsetDateTime) -> bool {
        let mut logs = self.logs();
        let mut standings = Vec::new();
        for repo in repos {
            let log = logs.of_repo(repo);
            let files = match area {
                Some(path) => log.files_in(path),
                None => log.files_since(now - RECENT),
            };
            standings.extend(files.iter().map(|file| Standing::of(&log.of_file(file))));
        }
        Together(standings).is_known(now)
    }

    pub fn smallest_part(
        &self,
        repo: &RepoId,
        area: Option<&str>,
        now: OffsetDateTime,
    ) -> SkillDial {
        let mut logs = self.logs();
        let log = logs.of_repo(repo);
        let files = match area {
            Some(path) => log.files_in(path),
            None => log.files_since(now - RECENT),
        };
        let dials = files.iter().map(|file| {
            let events = log.of_file(file);
            results::skill_dial(Standing::of(&events).level, &events)
        });
        let of_files_you_learn = dials.filter(|dial| *dial != SkillDial::None);
        of_files_you_learn.min().unwrap_or(SkillDial::None)
    }

    pub fn knows_the_concepts_in(&self, prompt: &str, now: OffsetDateTime) -> bool {
        let concepts = Concepts::read_or_none(&self.home);
        let logs = self.logs();
        let named = concepts.named_in(prompt).into_iter();
        let standings = named.map(|own| Standing::of(&about(&logs, &own.keys())));
        Together(standings.collect()).is_known(now)
    }

    pub fn every_line<T>(&self, read: impl FnOnce(&[&Happened]) -> T) -> T {
        let logs = self.logs();
        let mut lines: Vec<&Happened> = logs.all().flat_map(log::Log::everything).collect();
        lines.sort_by_key(|happened| happened.at);
        read(&lines)
    }

    pub fn knows_you(&self) -> bool {
        self.logs().all().any(|log| !log.is_empty())
    }

    fn read_again(&self) -> bool {
        self.logs().read_again()
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn about<'a>(logs: &'a Logs, keys: &HashSet<Key>) -> Vec<&'a Happened> {
    let own = logs.all().flat_map(|log| log.about_concept(keys));
    let mut events: Vec<&Happened> = own.collect();
    events.sort_by_key(|happened| happened.at);
    events
}

struct Together(Vec<Standing>);

impl Together {
    fn level(&self) -> u8 {
        let sum: usize = self.0.iter().map(|own| usize::from(own.level)).sum();
        let average = sum.checked_div(self.0.len()).unwrap_or(0);
        u8::try_from(average).unwrap_or(level::HIGHEST)
    }

    fn check_is_due(&self, now: OffsetDateTime) -> bool {
        self.0.iter().any(|own| own.check_is_due(now))
    }

    fn is_known(&self, now: OffsetDateTime) -> bool {
        self.level() >= KNOWN_FROM && !self.check_is_due(now)
    }

    fn last_proven(&self) -> Option<OffsetDateTime> {
        self.0.iter().filter_map(|own| own.last_proven).max()
    }
}

fn shown(
    each: &[Vec<&Happened>],
    together: &[&Happened],
    now: OffsetDateTime,
) -> LearnerAreaResult {
    let standings: Vec<Standing> = each.iter().map(|events| Standing::of(events)).collect();
    let dials = each.iter().zip(&standings);
    let dials = dials.map(|(events, own)| results::skill_dial(own.level, events));
    let skill_dial = dials.min().unwrap_or(SkillDial::None);
    let area = Together(standings);
    let abilities = results::abilities(together);
    let skips = ledgers::open_skips(together).into_iter();
    let debts: HashSet<&str> = skips.map(|skip| skip.debt).collect();
    LearnerAreaResult {
        level: area.level(),
        is_known: area.is_known(now),
        check_is_due: area.check_is_due(now),
        last_proven: area.last_proven().map(timestamp::of),
        skill_dial,
        weakest: results::weakest(&abilities),
        abilities,
        calibration: results::calibration(together),
        tasks_you_took_part_in: ledgers::tasks_you_took_part_in(together, now),
        black_boxes: count(each.iter().filter(|own| ledgers::unseen(own).is_some())),
        debts: count(debts.iter()),
        practice_items: 0,
        about: None,
        shows_up: Vec::new(),
    }
}

fn count(things: impl Iterator) -> u32 {
    u32::try_from(things.count()).unwrap_or(u32::MAX)
}

pub fn record(daemon: &Arc<Daemon>, repo: Option<&RepoId>, event: Event) -> io::Result<()> {
    let made_at = |session| daemon.session_file(session).ok()?.session_made_at;
    let event = Event {
        session_made_at: event.session.as_ref().and_then(made_at),
        concepts: concepts_of(daemon, repo, &event),
        ..event
    };
    let event = event.without_secrets(&daemon.secret_values());
    let stays = match (repo, &event.session) {
        (Some(repo), Some(session)) => daemon.repo_that_stays(session, repo),
        _ => repo.cloned(),
    };
    let event = if stays.is_none() && repo.is_some() {
        event.about(Vec::new())
    } else {
        event
    };
    let repo = stays.as_ref();
    let changed = LearnerChanged {
        repos: repo.cloned().into_iter().collect(),
        concepts: event.concepts.clone(),
    };
    daemon.learner().append(repo, event)?;
    daemon.notify_apps(method::LEARNER_CHANGED, changed);
    if let Some(repo) = repo.cloned() {
        let daemon = Arc::clone(daemon);
        tokio::task::spawn_blocking(move || daemon.learner().write_numbers(&repo));
    }
    Ok(())
}

pub fn save(daemon: &Arc<Daemon>, repo: Option<&RepoId>, event: Event) -> Result<(), RpcError> {
    record(daemon, repo, event).map_err(|error| {
        let reason = without_code(&error);
        RpcError::internal(format!("tako can't save what you learned: {reason}"))
    })
}

fn concepts_of(daemon: &Daemon, repo: Option<&RepoId>, event: &Event) -> Vec<String> {
    let is_a_question = matches!(
        event.what,
        What::Answered(_) | What::Gap { .. } | What::Skipped { .. }
    );
    match (repo, event.files.first()) {
        (Some(repo), Some(first)) if is_a_question && event.task.is_some() => {
            let tagged = daemon.learner().concepts_of(repo, first);
            if tagged.is_empty() {
                event.concepts.clone()
            } else {
                tagged
            }
        }
        _ => event.concepts.clone(),
    }
}

pub fn debt_of(daemon: &Daemon, run: &TaskRun, question: &str) -> String {
    let file = daemon.session_file(&run.session).ok();
    let made_at = file.and_then(|file| file.session_made_at);
    let made_at = made_at.map(|at| format!("-{at}")).unwrap_or_default();
    format!("{}{made_at}-{}-{question}", run.session, run.task.0)
}

pub fn tag(daemon: &Daemon, new: NewTag) -> io::Result<String> {
    let repos: BTreeSet<RepoId> = new.files.iter().map(|(repo, _)| repo.clone()).collect();
    let name = daemon.learner().tag(&new)?;
    let changed = LearnerChanged {
        repos: repos.into_iter().collect(),
        concepts: vec![name.clone()],
    };
    daemon.notify_apps(method::LEARNER_CHANGED, changed);
    Ok(name)
}

fn cant_read_concepts(daemon: &Daemon, error: &io::Error) -> RpcError {
    let path = Concepts::file(&daemon.config().home);
    let path = with_a_tilde(&path, env::home_dir().as_deref());
    RpcError::internal(format!("can't read {path}: {}", without_code(error)))
}

pub fn replay(daemon: &Daemon) -> Result<LearnerReplayResult, RpcError> {
    let months = recent_repos::months_now()?;
    let steps = daemon.learner().replay(months.a_week_ago);
    let steps = steps.map_err(|error| cant_read_concepts(daemon, &error))?;
    Ok(LearnerReplayResult { steps })
}

pub fn files_changed(daemon: &Daemon) {
    if daemon.learner().read_again() {
        daemon.notify_apps(method::LEARNER_CHANGED, LearnerChanged::default());
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use time::macros::datetime;

    use tako_protocol::learner::{Ability, Question};
    use tako_protocol::learning_session::Topic;

    use super::events::{Answer, Outcome};
    use super::test_events::{Story, sure};
    use super::*;

    const START: OffsetDateTime = datetime!(2026-01-05 09:00 UTC);

    fn repo() -> RepoId {
        RepoId("github.com/acme/api".to_string())
    }

    struct Setup {
        home: tempfile::TempDir,
        learner: Learner,
    }

    impl Setup {
        fn with(stories: &[Story]) -> Setup {
            let home = tempfile::tempdir().unwrap();
            let learner = Learner::new(home.path());
            for happened in stories.iter().flat_map(|story| &story.events) {
                learner
                    .append(Some(&repo()), happened.event.clone())
                    .unwrap();
            }
            Setup { home, learner }
        }

        fn code(&self, path: &str, now: OffsetDateTime) -> LearnerAreaResult {
            let area = Area::Code {
                repo: repo(),
                path: path.to_string(),
            };
            self.learner.area(&area, now)
        }

        fn knows(&self, area: Option<&str>, now: OffsetDateTime) -> bool {
            self.learner.knows(&[repo()], area, now)
        }
    }

    fn known(file: &str, times: usize) -> Story {
        (0..times).fold(Story::starts(START).in_files(&[file]), |story, _| {
            story.next_task().then(sure(Outcome::Right))
        })
    }

    #[test]
    fn a_folder_is_the_average_of_the_files_you_touched() {
        let setup = Setup::with(&[known("src/a.ts", 5), known("src/b.ts", 4)]);
        let now = START + Duration::days(1);
        assert_eq!(setup.code("src/", now).level, 4);
        assert!(setup.knows(Some("src/"), now));
        assert!(setup.knows(Some("src/a.ts"), now));
        assert!(!setup.knows(Some("docs/"), now));
        let with_a_new_one = Setup::with(&[known("src/a.ts", 5), known("src/b.ts", 2)]);
        assert!(!with_a_new_one.knows(Some("src/"), now));
    }

    #[test]
    fn a_due_check_makes_an_area_new_again() {
        let setup = Setup::with(&[known("src/a.ts", 4)]);
        let later = START + Duration::days(100);
        let area = setup.code("src/a.ts", later);
        assert_eq!((area.level, area.check_is_due), (4, true));
        assert!(!setup.knows(Some("src/a.ts"), later));
    }

    #[test]
    fn with_no_area_your_last_30_days_count() {
        let old = known("old.ts", 1);
        let mut new = known("new.ts", 4);
        new.events.iter_mut().for_each(|own| {
            own.at += Duration::days(60);
            own.event.at = timestamp::of(own.at);
        });
        let setup = Setup::with(&[old, new]);
        assert!(setup.knows(None, START + Duration::days(61)));
        assert!(!setup.knows(None, START + Duration::days(1)));
        assert!(!setup.knows(None, START + Duration::days(200)));
    }

    #[test]
    fn a_concept_counts_answers_from_every_repo() {
        let setup = Setup::with(&[]);
        let about = |story: &Story| Event {
            concepts: vec!["retries".to_string()],
            ..story.events[0].event.clone()
        };
        let one = Story::starts(START).then(sure(Outcome::Right));
        let two = Story::starts(START + Duration::days(1)).then(sure(Outcome::Right));
        let web = RepoId("github.com/acme/web".to_string());
        setup.learner.append(Some(&web), about(&one)).unwrap();
        setup.learner.append(None, about(&two)).unwrap();
        let concept = Area::Concept {
            name: "retries".to_string(),
        };
        let level = |learner: &Learner| learner.area(&concept, START).level;
        assert_eq!(level(&setup.learner), 1);
        let next = Event {
            task: Some(tako_protocol::task::TaskId("task-9".to_string())),
            ..about(&two)
        };
        setup.learner.append(None, next).unwrap();
        assert_eq!(level(&setup.learner), 2);
        assert_eq!(level(&Learner::new(setup.home.path())), 2);
    }

    #[test]
    fn a_prompt_with_no_repo_is_known_when_you_know_its_concepts() {
        let setup = Setup::with(&[]);
        let new = NewTag {
            name: "OAuth".to_string(),
            about: "How an app gets access without your password".to_string(),
            files: Vec::new(),
        };
        setup.learner.tag(&new).unwrap();
        for happened in known("a.ts", 4).events {
            let event = Event {
                concepts: vec!["o-auth".to_string()],
                files: Vec::new(),
                ..happened.event
            };
            setup.learner.append(None, event).unwrap();
        }
        let now = START + Duration::days(1);
        let knows = |prompt: &str| setup.learner.knows_the_concepts_in(prompt, now);
        assert!(knows("How does OAuth keep my password safe?"));
        assert!(!knows("How does DNS work?"));
    }

    #[test]
    fn the_numbers_you_can_read_say_what_tako_counted() {
        let setup = Setup::with(&[known("src/a.ts", 4)]);
        setup.learner.write_numbers(&repo());
        let path = setup
            .home
            .path()
            .join("repos/github.com/acme/api/areas.json");
        let areas: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            areas["files"]["src/a.ts"],
            serde_json::json!({
                "level": 4,
                "last_proven": "2026-01-05T13:00:00Z",
                "next_check": "2026-04-05T13:00:00Z",
                "skill_dial": "none",
                "right": { "reading": { "answers": 4, "percent": 100 } },
                "right_when": { "certain": { "answers": 4, "percent": null } },
            })
        );
    }

    #[test]
    fn a_log_you_edit_by_hand_counts_again() {
        let setup = Setup::with(&[known("src/a.ts", 4)]);
        assert!(!setup.learner.read_again());
        let log = setup
            .home
            .path()
            .join("repos/github.com/acme/api/events.jsonl");
        fs::write(log, "").unwrap();
        assert!(setup.learner.read_again());
        assert!(!setup.knows(Some("src/a.ts"), START));
    }

    #[test]
    fn your_level_in_a_topic_is_the_average_of_its_files_that_you_touched() {
        let setup = Setup::with(&[known("src/a.ts", 5), known("src/b.ts", 2)]);
        let level = |files: &[&str]| {
            let topic = Topic {
                name: "Retries".to_string(),
                repo: Some(repo()),
                files: files.iter().map(ToString::to_string).collect(),
                concepts: Vec::new(),
            };
            setup.learner.level_of(&topic)
        };
        assert_eq!(level(&["src/a.ts", "src/b.ts", "src/new.ts"]), 3);
        assert_eq!(level(&["src/b.ts"]), 2);
        assert_eq!(level(&["src/new.ts"]), 0);
        assert_eq!(level(&[]), 0);
    }

    #[test]
    fn your_part_is_as_big_as_the_file_you_know_least_of_those_you_learn() {
        let filled = |file: &str, times: usize| {
            let start = Story::starts(START).in_files(&[file]);
            (0..times).fold(start, |story, _| {
                let answer = What::Answered(Answer {
                    question: Question::Blank,
                    ability: Ability::Understanding,
                    outcome: Outcome::Right,
                    confidence: None,
                    seconds: 90,
                });
                story.then(answer).next_task()
            })
        };
        let once = filled("src/sync/client.rs", 1);
        let twice = filled("src/sync/queue.rs", 2);
        let now = twice.now;
        let part = |stories: &[Story], area: Option<&str>| {
            let setup = Setup::with(stories);
            setup.learner.smallest_part(&repo(), area, now)
        };
        assert_eq!(part(&[], None), SkillDial::None);
        assert_eq!(part(std::slice::from_ref(&twice), None), SkillDial::Large);
        assert_eq!(
            part(&[once.clone(), twice.clone()], None),
            SkillDial::Medium
        );
        let queue = Some("src/sync/queue.rs");
        assert_eq!(part(&[once, twice], queue), SkillDial::Large);
    }
}
