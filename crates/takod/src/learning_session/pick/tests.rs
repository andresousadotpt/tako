use std::fs;

use serde_json::json;
use tako_protocol::learner::{Ability, Question};
use time::Duration;
use time::macros::datetime;

use super::*;
use crate::git::test_repo;
use crate::learner::events::{Answer, Happened, Outcome, ShippedBy, What};
use crate::learner::test_events::Story;
use crate::practice::samples::why_a_key;
use crate::practice::{ItemState, Lines, Shelf, Source, SourceLines};

const START: OffsetDateTime = datetime!(2026-12-20 09:00 UTC);
const REPO: &str = "github.com/acme/api";

struct Setup {
    home: tempfile::TempDir,
    folder: tempfile::TempDir,
}

impl Setup {
    fn with_files(files: &[&str]) -> Setup {
        let setup = Setup {
            home: tempfile::tempdir().unwrap(),
            folder: tempfile::tempdir().unwrap(),
        };
        for file in files {
            let path = setup.folder.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "send()\n").unwrap();
        }
        setup
    }

    fn log(&self, file: &str, events: &[Happened]) {
        let path = self.home.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let before = fs::read_to_string(&path).unwrap_or_default();
        let lines = events.iter().map(|own| &own.event);
        let lines = lines.map(|event| serde_json::to_string(event).unwrap() + "\n");
        fs::write(path, before + &lines.collect::<String>()).unwrap();
    }

    fn learned(&self, story: &Story) {
        self.log(&format!("repos/{REPO}/events.jsonl"), &story.events);
    }

    fn set_aside(&self, path: &str, question: &str, state: ItemState) {
        let lines = SourceLines::new(path, Lines { from: 1, to: 1 }, "send()\n");
        let mut item = why_a_key(Source::Code(lines));
        item.question = question.to_string();
        item.head.state = Some(state);
        item.head.concepts.clear();
        let repo = RepoId(REPO.to_string());
        Shelf::of(self.home.path(), Some(&repo)).put(&item).unwrap();
    }

    fn still_unclear(&self, line: &serde_json::Value) {
        let notes = self.home.path().join("notes");
        fs::create_dir_all(&notes).unwrap();
        fs::write(notes.join("why.md"), "Why the version goes up\n").unwrap();
        let learner = self.home.path().join("learner");
        fs::create_dir_all(&learner).unwrap();
        fs::write(learner.join("unclear.json"), json!([line]).to_string()).unwrap();
    }

    fn rows_in(&self, inside: Option<&str>) -> Vec<Suggestion> {
        let place = Place {
            repo: RepoId(REPO.to_string()),
            folder: self.folder.path().to_path_buf(),
            is_plain: true,
        };
        self.pick(&[place], inside)
    }

    fn rows(&self) -> Vec<Suggestion> {
        self.rows_in(None)
    }

    fn rows_with_no_folder(&self) -> Vec<Suggestion> {
        self.pick(&[], None)
    }

    fn pick(&self, places: &[Place], inside: Option<&str>) -> Vec<Suggestion> {
        let session = SessionId("api-1".to_string());
        let made_at = "2026-01-05T08:00:00Z".to_string();
        Pick {
            home: self.home.path(),
            learner: &Learner::new(self.home.path()),
            git: &test_repo::git(),
            places,
            inside,
            sessions: &SessionsMadeAt::from([(session.clone(), Some(made_at))]),
            titles: &BTreeMap::from([(session, "How the retry sends a key".to_string())]),
            now: START + Duration::days(3),
        }
        .rows()
    }
}

fn about(file: &str) -> Story {
    Story::starts(START).in_files(&[file])
}

fn shipped() -> What {
    What::Shipped {
        lines: 9,
        by: ShippedBy::PullRequest,
        learning_off: false,
        arm: None,
    }
}

fn answered(ability: Ability, outcome: Outcome) -> What {
    What::Answered(Answer {
        question: Question::Guess,
        ability,
        outcome,
        confidence: None,
        seconds: 5,
    })
}

fn names(rows: &[Suggestion]) -> Vec<&str> {
    rows.iter().map(|row| row.topic.name.as_str()).collect()
}

#[test]
fn a_new_user_has_no_rows() {
    let setup = Setup::with_files(&["a.ts"]);
    assert!(setup.rows().is_empty());
    assert!(setup.rows_with_no_folder().is_empty());
}

#[test]
fn each_source_gives_its_first_topic_in_order_and_five_at_most() {
    let setup = Setup::with_files(&[
        "routes/sync.ts",
        "client.ts",
        "cache.ts",
        "older.ts",
        "dns.ts",
        "hard.ts",
        "weak.ts",
    ]);
    setup.still_unclear(&json!({
        "note": "why",
        "repo": REPO,
        "files": ["routes/sync.ts"],
        "at": "2026-12-21T10:00:00Z",
    }));
    setup.learned(&about("client.ts").after_days(2).then(shipped()));
    setup.learned(&about("cache.ts").after_days(1).next_session().skip("new"));
    setup.learned(&about("older.ts").next_session().skip("old"));
    let long_ago = |file| Story::starts(START - Duration::days(30)).in_files(&[file]);
    let dns = (0..3).fold(long_ago("dns.ts"), |story, _| {
        story.next_task().then(shipped())
    });
    setup.learned(&dns);
    setup.learned(&long_ago("older.ts").then(shipped()));
    setup.set_aside("hard.ts", "Why does it wait?", ItemState::Later);
    setup.set_aside("weak.ts", "Why does it stop?", ItemState::Changed);
    let weak = [Outcome::Right, Outcome::Wrong, Outcome::Wrong];
    let weak = weak.iter().fold(about("weak.ts"), |story, outcome| {
        story.then(answered(Ability::Debugging, *outcome))
    });
    setup.learned(&weak);

    let rows = setup.rows();
    assert_eq!(
        names(&rows),
        [
            "Why the version goes up",
            "How the retry sends a key",
            "older.ts",
            "dns.ts",
            "hard.ts"
        ]
    );
    assert!(matches!(rows[0].why, WhySuggested::StillUnclear { .. }));
    assert_eq!(rows[1].topic.files, ["client.ts"]);
    assert!(matches!(&rows[2].why, WhySuggested::Skipped { debt, .. } if debt == "old"));
    assert_eq!(rows[3].why, WhySuggested::BlackBox { times: 3 });
    assert_eq!(rows[4].why, WhySuggested::TooHard { items: 1 });

    let weakest = setup.rows_in(Some("weak.ts"));
    assert_eq!(names(&weakest), ["weak.ts"]);
    assert_eq!(weakest[0].why, WhySuggested::Stale { items: 1 });
}

#[test]
fn your_weakest_ability_needs_three_answers_and_a_level_below_four() {
    let setup = Setup::with_files(&["few.ts", "weak.ts"]);
    let wrong = || answered(Ability::Debugging, Outcome::Wrong);
    setup.learned(&about("few.ts").then(wrong()).then(wrong()));
    let right = || answered(Ability::Debugging, Outcome::Right);
    let weak = about("weak.ts").then(right()).then(wrong()).then(wrong());
    setup.learned(&weak);
    let rows = setup.rows();
    assert_eq!(names(&rows), ["weak.ts"]);
    let WhySuggested::WeakestAbility { ability, right } = rows[0].why else {
        panic!("{rows:?}");
    };
    assert_eq!(ability, Ability::Debugging);
    assert_eq!((right.answers, right.percent), (3, Some(33)));
}

#[test]
fn a_topic_shows_once_at_its_higher_place() {
    let setup = Setup::with_files(&["client.ts"]);
    setup.learned(&about("client.ts").then(shipped()).skip("one"));
    let rows = setup.rows();
    assert_eq!(rows.len(), 1);
    assert!(matches!(rows[0].why, WhySuggested::JustShipped { .. }));
}

#[test]
fn a_file_that_isnt_there_gives_its_place_to_the_next() {
    let setup = Setup::with_files(&["there.ts"]);
    setup.learned(&about("gone.ts").skip("one"));
    setup.learned(&about("there.ts").after_days(1).skip("two"));
    setup.learned(&about("unmerged.ts").after_days(2).then(shipped()));
    assert_eq!(names(&setup.rows()), ["there.ts"]);
}

#[test]
fn code_that_shipped_over_a_week_ago_isnt_just_shipped() {
    let setup = Setup::with_files(&["client.ts"]);
    let old = Story::starts(START - Duration::days(5)).in_files(&["client.ts"]);
    setup.learned(&old.then(shipped()).then(What::Read));
    assert!(setup.rows().is_empty());
}

#[test]
fn a_path_keeps_only_what_is_in_it() {
    let setup = Setup::with_files(&["src/a.ts", "web/b.ts"]);
    setup.learned(&about("src/a.ts").skip("one"));
    setup.learned(&about("web/b.ts").after_days(1).skip("two"));
    setup.learned(&Story::starts(START).in_files(&[]).skip("three"));
    assert_eq!(names(&setup.rows_in(Some("web/"))), ["web/b.ts"]);
    assert_eq!(names(&setup.rows_in(Some("docs"))), [""; 0]);
}

#[test]
fn with_no_folder_only_what_has_no_repo_shows() {
    let setup = Setup::with_files(&["client.ts"]);
    setup.learned(&about("client.ts").skip("of-the-repo"));
    let mut of_no_repo = Story::starts(START).in_files(&[]).skip("of-no-repo");
    for happened in &mut of_no_repo.events {
        happened.event.concepts = vec!["OAuth".to_string()];
    }
    setup.log("learner/events.jsonl", &of_no_repo.events);
    let rows = setup.rows_with_no_folder();
    assert_eq!(names(&rows), ["OAuth"]);
    assert_eq!(rows[0].topic.repo, None);
    assert_eq!(names(&setup.rows()), ["client.ts"]);
}

#[test]
fn your_last_line_goes_away_with_its_note() {
    let setup = Setup::with_files(&["a.ts"]);
    let line =
        json!({ "note": "why", "repo": REPO, "files": ["a.ts"], "at": "2026-12-21T10:00:00Z" });
    setup.still_unclear(&line);
    assert_eq!(names(&setup.rows()), ["Why the version goes up"]);
    assert!(setup.rows_with_no_folder().is_empty());
    fs::remove_file(setup.home.path().join("notes/why.md")).unwrap();
    assert!(setup.rows().is_empty());
}

#[test]
fn the_pretest_trains_what_you_get_wrong_most() {
    let setup = Setup::with_files(&["sync.ts", "new.ts"]);
    let answers = [
        answered(Ability::Debugging, Outcome::Wrong),
        answered(Ability::Debugging, Outcome::Wrong),
        answered(Ability::Debugging, Outcome::Right),
        answered(Ability::Reading, Outcome::Right),
        answered(Ability::Reading, Outcome::Right),
        answered(Ability::Reading, Outcome::Right),
    ];
    let story = answers
        .into_iter()
        .fold(about("sync.ts"), |story, what| story.next_task().then(what));
    setup.learned(&story);
    let weakest = |file: &str| {
        let topic = Topic {
            name: file.to_string(),
            repo: Some(RepoId(REPO.to_string())),
            files: vec![file.to_string()],
            concepts: Vec::new(),
        };
        Learner::new(setup.home.path()).weakest_ability(&topic)
    };

    assert_eq!(weakest("sync.ts"), Some(Ability::Debugging));
    assert_eq!(weakest("new.ts"), None);
}

#[test]
#[ignore = "measures the speed: run it in a release build"]
fn a_thousand_items_and_ten_thousand_events() {
    let names: Vec<String> = (0..500).map(|number| format!("src/{number}.ts")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let setup = Setup::with_files(&files);
    for (number, file) in (0..1000).zip(files.iter().cycle()) {
        setup.set_aside(file, &format!("Question {number}?"), ItemState::Later);
    }
    let wrong = || answered(Ability::Debugging, Outcome::Wrong);
    let story = files
        .iter()
        .cycle()
        .take(5000)
        .fold(Story::starts(START), |story, file| {
            story
                .next_task()
                .in_files(&[file])
                .then(shipped())
                .then(wrong())
        });
    setup.learned(&story);
    for round in 0..3 {
        let started = std::time::Instant::now();
        let rows = setup.rows().len();
        println!("round {round}: {rows} rows in {:?}", started.elapsed());
    }
}
