use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use jiff::{Timestamp, ToSpan, ZonedDateTime};
use serde_json::json;
use tako_integration::arms::{params, rpc_error};
use tako_integration::git::git;
use tako_integration::loops::{Actor, HOME, LoopTest, turn};
use tako_integration::{WAIT, next_notification_named};
use tako_protocol::learner::Area;
use tako_protocol::practice::{
    Asks, ItemRef, ItemSource, PracticeAnswerParams, PracticeAnswerResult, PracticeChanged,
    PracticeListResult, PracticeOfferParams, PracticeQuickItemParams, PracticeReply,
    PracticeSetAsideParams, PracticeSkipParams, PracticeSourceParams, Recall, RightAnswer,
    SetAside, ShownGap, Verdict,
};
use tako_protocol::storage::{RepoId, SettingsSetParams};
use tako_protocol::task::Task;
use tako_protocol::types::SessionId;
use tako_protocol::{code, method};

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str =
    "name: ship\nintent: feature\nstages:\n    - stage: write\n      arms: [writer]\n";
const POLL: Duration = Duration::from_millis(20);
const NET: &str = "function backoff(i) {\n  return 200 * 2 ** i\n}\n";
const NET_HASH: &str = "26539d5e7d8a9a8b";
const TRACE: &str =
    "format: trace\nchoices: [\"200\", \"400\"]\nright: 2\ncode: backoff(1)\ncommand: node net.ts";
const MADE: &str = "made: { at: 2026-12-01T10:00:00Z, by: scribe, from: new, session: s, task: task-1, arm: scribe-1 }";

struct Setup {
    test: LoopTest,
    repo: RepoId,
    commit: String,
}

impl Setup {
    fn new() -> Setup {
        let done = turn("", "Done.");
        let writer = Actor {
            name: "writer",
            fields: "tools: [read]",
            turns: &done,
        };
        let test = LoopTest::prepare(FAKE_AGENT, SHIP, &[writer]);
        let started = Instant::now();
        let repo = loop {
            let mut repos = test.arms.app.list_repos().unwrap().repos;
            if let Some(listed) = repos.pop() {
                break listed.repo;
            }
            assert!(started.elapsed() < WAIT, "the repo has no ID");
            thread::sleep(POLL);
        };
        let mut setup = Setup {
            test,
            repo,
            commit: String::new(),
        };
        setup.commit = setup.write_net(NET);
        setup
    }

    fn write_net(&self, text: &str) -> String {
        let folder = self.test.repo.path();
        fs::write(folder.join("net.ts"), text).unwrap();
        git(folder, &["add", "."]);
        git(folder, &["commit", "-m", "Change net.ts"]);
        git(folder, &["rev-parse", "HEAD"]).trim().to_string()
    }

    fn folder(&self, repo: Option<&RepoId>) -> PathBuf {
        let home = self.test.home.path();
        let parent = repo.map_or_else(
            || home.to_path_buf(),
            |repo| home.join("repos").join(&repo.0),
        );
        parent.join("practice")
    }

    fn put(&self, repo: Option<&RepoId>, name: &str, fields: &str, answer: &str) -> ItemRef {
        let folder = self.folder(repo);
        fs::create_dir_all(&folder).unwrap();
        let text = format!(
            "---\n{fields}\nability: reading\n{MADE}\n---\n\nWhat about {name}?\n\n## Answer\n\n{answer}\n"
        );
        fs::write(folder.join(format!("{name}.md")), text).unwrap();
        ItemRef {
            repo: repo.cloned(),
            name: name.to_string(),
        }
    }

    fn put_with_code(&self, name: &str, fields: &str) -> ItemRef {
        let Setup { commit, .. } = self;
        let source = format!(
            "source: {{ code: net.ts, lines: 1-3, hash: {NET_HASH}, commit: \"{commit}\" }}"
        );
        self.put(
            Some(&self.repo),
            name,
            &format!("{fields}\n{source}"),
            "It doubles.",
        )
    }

    fn put_a_flashcard(&self, name: &str) -> ItemRef {
        let fields = "format: flashcard\nsource: { doc: https://example.com/spec, tier: 1 }";
        self.put(None, name, fields, "It throws.")
    }

    fn was_right_six_days_ago(&self, item: &str) -> PathBuf {
        let at = Timestamp::now() - 144.hours();
        let review = json!({ "at": at, "item": item, "rating": "good", "seconds": 4 });
        let log = self
            .folder(Some(&self.repo))
            .with_file_name("reviews.jsonl");
        fs::write(&log, format!("{review}\n")).unwrap();
        log
    }

    fn offer(&self) -> usize {
        let params = PracticeOfferParams {
            session: self.test.arms.session.clone(),
            seen: Vec::new(),
        };
        self.test.arms.app.practice_offer(&params).unwrap().items
    }

    fn list(&self) -> PracticeListResult {
        self.test.arms.app.practice_list().unwrap()
    }

    fn answer(&self, item: &ItemRef, reply: PracticeReply) -> PracticeAnswerResult {
        self.answer_in(None, item, reply)
    }

    fn answer_in(
        &self,
        flash_round: Option<SessionId>,
        item: &ItemRef,
        reply: PracticeReply,
    ) -> PracticeAnswerResult {
        let params = PracticeAnswerParams {
            item: item.clone(),
            reply,
            seconds: 5,
            flash_round,
        };
        self.test.arms.app.practice_answer(&params).unwrap()
    }

    fn set_aside(&self, item: &ItemRef, to: SetAside) {
        let item = item.clone();
        let params = PracticeSetAsideParams { item, to };
        self.test.arms.app.practice_set_aside(&params).unwrap();
    }

    fn level(&self) -> u32 {
        let area = Area::Code {
            repo: self.repo.clone(),
            path: "net.ts".to_string(),
        };
        let area = self.test.arms.app.learner_area(&area).unwrap();
        area.abilities.iter().map(|own| own.right.answers).sum()
    }
}

fn in_days(days: i32) -> Option<String> {
    let today = ZonedDateTime::now().date();
    Some(today.saturating_add(days.days()).to_string())
}

fn words(text: &str) -> PracticeReply {
    PracticeReply::Words {
        text: text.to_string(),
    }
}

#[test]
fn a_flashcard_shows_its_back_and_when_each_button_brings_it_back() {
    let setup = Setup::new();
    let item = setup.put_a_flashcard("retry");
    let list = setup.list();
    let Asks::Rating { back, days } = &list.ready[0].asks else {
        panic!("{list:?}");
    };
    assert_eq!(back, "It throws.");
    assert_eq!(Some(days.forgot.clone()), in_days(1));
    assert_eq!(Some(days.easily.clone()), in_days(14));
    let easily = PracticeReply::Rated {
        recall: Recall::Easily,
    };
    let result = setup.answer(&item, easily);
    assert_eq!(
        (result.verdict, result.comes_back),
        (Verdict::Rated, in_days(14))
    );
    let list = setup.list();
    assert_eq!((list.ready.len(), list.next), (0, in_days(14)));
}

#[test]
fn the_list_never_holds_the_right_answer() {
    let setup = Setup::new();
    let fields = "format: trace\nchoices: [\"200\", \"400\"]\nright: 2\ncode: backoff(1)\ncommand: node net.ts";
    let item = setup.put_with_code("trace", fields);
    let listed = serde_json::to_string(&setup.list()).unwrap();
    assert!(!listed.contains("It doubles."), "{listed}");
    assert!(!listed.contains("right"), "{listed}");
    let result = setup.answer(&item, PracticeReply::Choice { choice: 0 });
    assert_eq!(result.verdict, Verdict::Wrong { gap: None });
    assert_eq!(result.right, Some(RightAnswer::Choice { choice: 1 }));
    assert_eq!(result.answer, "It doubles.");
    assert_eq!(result.comes_back, in_days(1));
    assert_eq!(setup.level(), 1);
}

#[test]
fn a_gap_with_no_test_that_tako_knows_is_checked_against_the_source() {
    let setup = Setup::new();
    let fields = "format: coding\ncode: \"function backoff(i) {\\n  return 200 * ____\\n}\"\ncommand: npm test";
    let item = setup.put_with_code("gap", fields);
    let asks = &setup.list().ready[0].asks;
    assert_eq!(*asks, Asks::Gap { command: None });
    let gap = |text: &str| PracticeReply::Gap {
        text: text.to_string(),
        shown: ShownGap {
            code: "function backoff(i) {\n  return 200 * ____\n}".to_string(),
            command: None,
        },
    };
    let other = setup.answer(&item, gap("(1 << i)"));
    assert!(matches!(
        other.verdict,
        Verdict::RateYourself { days: Some(_) }
    ));
    assert_eq!(other.comes_back, None);
    assert_eq!(setup.list().ready.len(), 1);
    let right = setup.answer(&item, gap("2**i"));
    assert_eq!(right.verdict, Verdict::Right);
}

#[test]
fn an_item_whose_code_changed_shows_what_changed_and_is_over() {
    let setup = Setup::new();
    let item = setup.put_with_code("changed", "format: explain\nstate: changed");
    setup.write_net("function backoff(i) {\n  return 100 * 2 ** i\n}\n");
    let list = setup.list();
    assert!(list.ready[0].has_changed);
    let result = setup.answer(&item, words("It waits less"));
    assert_eq!(result.verdict, Verdict::RateYourself { days: None });
    let diff = result.diff.unwrap();
    assert!(
        diff.contains("-  return 200 * 2 ** i\n+  return 100 * 2 ** i"),
        "{diff}"
    );
    let recall = Recall::WithEffort;
    let result = setup.answer(&item, PracticeReply::Rated { recall });
    assert_eq!(result.comes_back, None);
    let list = setup.list();
    assert_eq!((list.ready.len(), list.next), (0, None));
}

#[test]
fn an_error_hides_its_fix_until_you_answer() {
    let setup = Setup::new();
    let fields = "format: multiple_choice\nchoices: [Never awaited, Server down]\nright: 1\nsource: { error: received Promise, fix: \"+await send()\", passed_with: npm test }";
    let item = setup.put(
        Some(&setup.repo),
        "error",
        fields,
        "The call was never awaited.",
    );
    let listed = &setup.list().ready[0];
    assert_eq!(listed.error.as_deref(), Some("received Promise"));
    let command = "npm test".to_string();
    assert_eq!(listed.source, ItemSource::Command { command });
    let sent = serde_json::to_string(listed).unwrap();
    assert!(!sent.contains("+await"), "{sent}");
    let result = setup.answer(&item, PracticeReply::Choice { choice: 0 });
    assert_eq!(result.verdict, Verdict::Right);
    assert_eq!(result.diff.as_deref(), Some("+await send()"));
}

#[test]
fn flag_and_too_hard_take_an_item_away_and_undo_brings_it_back() {
    let setup = Setup::new();
    let item = setup.put_a_flashcard("retry");
    for away in [SetAside::Flagged, SetAside::TooHard] {
        setup.set_aside(&item, away);
        assert_eq!(setup.list().ready.len(), 0, "{away:?}");
        setup.set_aside(&item, SetAside::Back { has_changed: false });
        assert_eq!(setup.list().ready.len(), 1, "{away:?}");
    }
    let log = setup.folder(None).join("reviews.jsonl");
    assert!(!log.exists());
}

#[test]
fn the_source_shows_its_lines_as_they_were() {
    let setup = Setup::new();
    let item = setup.put_with_code("why", "format: explain");
    setup.write_net("gone\n");
    let source = PracticeSourceParams { item };
    let shown = setup.test.arms.app.practice_source(&source).unwrap();
    assert_eq!(shown.text.as_deref(), Some(NET.trim_end()));
}

#[test]
fn a_file_you_change_by_hand_changes_the_count() {
    let setup = Setup::new();
    setup.put_a_flashcard("retry");
    let changed = next_notification_named(&setup.test.arms.app, method::PRACTICE_CHANGED);
    let changed: PracticeChanged = params(&changed);
    assert_eq!(changed.ready, 1);
}

#[test]
fn an_item_that_isnt_there_is_not_found() {
    let setup = Setup::new();
    let item = ItemRef {
        repo: None,
        name: "../settings".to_string(),
    };
    let source = PracticeSourceParams { item };
    let error = setup.test.arms.app.practice_source(&source);
    assert_eq!(rpc_error(error).code, code::NOT_FOUND);
}

#[test]
fn the_review_log_says_if_an_arm_worked_when_you_answered() {
    let setup = Setup::new();
    let item = setup.put_a_flashcard("retry");
    let forgot = PracticeReply::Rated {
        recall: Recall::Forgot,
    };
    setup.answer(&item, forgot.clone());
    let waits = format!(
        "    - expect: session/prompt\n    - wait_for_file: \"{HOME}/asked\"\n    - end_turn\n"
    );
    setup.test.set_turns("writer", &waits);
    setup.test.arms.start("writer", "Add the retry");
    setup.test.until_prompted("writer");
    setup.answer(&item, forgot);
    let log = setup.test.home.path().join("practice/reviews.jsonl");
    let log = fs::read_to_string(log).unwrap();
    let worked: Vec<&str> = log
        .lines()
        .map(|line| line.rsplit_once(',').unwrap().1)
        .collect();
    assert_eq!(worked, ["\"arms_worked\":false}", "\"arms_worked\":true}"]);
}

#[test]
fn a_flash_round_asks_an_item_you_know_and_its_answer_says_so() {
    let setup = Setup::new();
    let item = setup.put_with_code("trace", TRACE);
    let app = &setup.test.arms.app;
    let next = |seen: &[ItemRef]| {
        let seen = seen.to_vec();
        let next = app.practice_quick_item(&PracticeQuickItemParams { seen });
        next.unwrap().item
    };
    assert_eq!(next(&[]), None);
    let log = setup.was_right_six_days_ago("trace");
    let shown = next(&[]).unwrap();
    assert_eq!(shown.item, item);
    assert!(
        !serde_json::to_string(&shown)
            .unwrap()
            .contains("It doubles.")
    );
    assert_eq!(next(std::slice::from_ref(&item)), None);
    let session = setup.test.arms.session.clone();
    let result = setup.answer_in(Some(session), &item, PracticeReply::Choice { choice: 0 });
    assert_eq!(result.comes_back, in_days(1));
    assert_eq!(next(&[]), None);
    let last = |text: String| text.lines().last().unwrap().to_string();
    let review = last(fs::read_to_string(&log).unwrap());
    assert!(
        review.ends_with(",\"asked_in\":\"flash_round\"}"),
        "{review}"
    );
    let event = last(setup.test.learner_events());
    assert!(event.contains("\"question\":\"flash_round\""), "{event}");
    assert!(!event.contains("\"task\""), "{event}");
}

#[test]
fn a_whole_flash_round_goes_in_the_log_while_an_arm_works() {
    let setup = Setup::new();
    let app = &setup.test.arms.app;
    let names = ["one", "two", "three"];
    let log = setup
        .folder(Some(&setup.repo))
        .with_file_name("reviews.jsonl");
    let mut known = String::new();
    for name in names {
        setup.put_with_code(name, TRACE);
        setup.was_right_six_days_ago(name);
        known.push_str(&fs::read_to_string(&log).unwrap());
    }
    fs::write(&log, known).unwrap();
    let works = format!(
        "    - expect: session/prompt\n    - wait_for_file: \"{HOME}/asked\"\n    - end_turn\n"
    );
    setup.test.set_turns("writer", &works);
    setup.test.arms.start("writer", "Add the retry");
    setup.test.until_prompted("writer");
    assert_eq!(setup.offer(), 3);
    let session = setup.test.arms.session.clone();
    let mut seen = Vec::new();
    for choice in [1, 0, 1] {
        let next = PracticeQuickItemParams { seen: seen.clone() };
        let shown = app.practice_quick_item(&next).unwrap().item.unwrap();
        let reply = PracticeReply::Choice { choice };
        let result = setup.answer_in(Some(session.clone()), &shown.item, reply);
        assert_eq!(result.verdict == Verdict::Right, choice == 1);
        assert_eq!(result.comes_back == in_days(1), choice == 0);
        seen.push(shown.item);
    }
    let reviews = fs::read_to_string(&log).unwrap();
    let in_the_round: Vec<&str> = reviews.lines().skip(3).collect();
    assert_eq!(in_the_round.len(), 3);
    for review in in_the_round {
        assert!(review.contains("\"arms_worked\":true"), "{review}");
        assert!(review.contains("\"asked_in\":\"flash_round\""), "{review}");
    }
    assert!(setup.list().ready.is_empty());
    seen.sort_by(|one, other| one.name.cmp(&other.name));
    let asked: Vec<&str> = seen.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(asked, ["one", "three", "two"]);
}

#[test]
fn a_flash_round_comes_once_an_hour_and_never_when_you_ship() {
    let setup = Setup::new();
    let app = &setup.test.arms.app;
    let offer = || setup.offer();
    let set = |key: &str, value: &str| {
        let shown = app.get_settings().unwrap().values[key].clone();
        let key = vec![key.to_string()];
        let value = json!(value);
        app.set_setting(&SettingsSetParams { key, value, shown })
            .unwrap();
    };
    assert_eq!(offer(), 0);
    setup.put_with_code("trace", TRACE);
    setup.was_right_six_days_ago("trace");
    set("flash_rounds", "off");
    assert_eq!(offer(), 0);
    set("flash_rounds", "on");
    set("learning_dial", "ship");
    assert_eq!(offer(), 0);
    set("learning_dial", "balanced");
    assert_eq!(offer(), 1);
    assert_eq!(offer(), 0);
}

#[test]
fn six_skips_make_flash_rounds_rare_and_are_no_debt() {
    let setup = Setup::new();
    let app = &setup.test.arms.app;
    setup.put_with_code("trace", TRACE);
    setup.was_right_six_days_ago("trace");
    let last_offer = setup.folder(None).join("flash-round.json");
    let an_hour_later = || {
        fs::remove_file(&last_offer).unwrap();
        setup.offer()
    };
    assert_eq!(setup.offer(), 1);
    let session = setup.test.arms.session.clone();
    let skip = PracticeSkipParams { session };
    for _ in 0..5 {
        app.practice_skip(&skip).unwrap();
    }
    assert_eq!(an_hour_later(), 1);
    app.practice_skip(&skip).unwrap();
    assert_eq!(an_hour_later(), 0);
    assert_eq!(setup.offer(), 0);
    assert_eq!(an_hour_later(), 0);
    assert_eq!(an_hour_later(), 1);
    assert_eq!(app.learner_debt().unwrap().skipped, []);
    let session = SessionId("no-such-session".to_string());
    let error = app.practice_skip(&PracticeSkipParams { session });
    assert_eq!(rpc_error(error).code, code::NOT_FOUND);
}

#[test]
fn the_seconds_of_a_flash_round_count_in_the_task() {
    let setup = Setup::new();
    let item = setup.put_a_flashcard("retry");
    setup.test.arms.start("writer", "/ship Add a retry");
    let session = setup.test.arms.session.clone();
    let forgot = PracticeReply::Rated {
        recall: Recall::Forgot,
    };
    setup.answer_in(Some(session), &item, forgot);
    let seconds = |task: &Task| task.run.as_ref().map(|run| run.flash_round_seconds);
    setup.test.until_task(|task| seconds(task) == Some(5));
}
