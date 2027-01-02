#![cfg(debug_assertions)]

mod notifier;
mod permission;

use std::fs;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tako_integration::arms::rpc_error;
use tako_integration::fake_notifier::{Does, FakeNotifier};
use tako_integration::git::repo_with_readme;
use tako_integration::loops::{Actor, LoopTest, turn};
use tako_integration::{TestTakod, WAIT};
use tako_protocol::guess::{GuessReply, TaskAnswerParams};
use tako_protocol::notifier::{
    About, AppInFrontParams, CanPost, NotificationButton, NotificationLevel,
};
use tako_protocol::schedule::{RunId, ScheduleId, ScheduleParams, ScheduleRunParams};
use tako_protocol::storage::SettingsSetParams;
use tako_protocol::types::{ClientKind, Empty};
use tako_protocol::{Client, code, method};
use tako_testkit::TempHome;
use takod::app_check::AppRule;
use takod::{CoachTimes, Config};

const POLL: Duration = Duration::from_millis(20);
const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const GUESSES: &str = "name: ship\nintent: feature\nstages:\n    - stage: predict\n    - stage: write\n      arms: [writer]\n    - stage: compare\n";
const FAILS: &str = "name: backup\nrun: exit 3\ncron: \"0 3 * * *\"\n";

struct Setup {
    takod: TestTakod,
    app: Client,
    notifier: Arc<FakeNotifier>,
}

fn start(notify: &str, does: &[Does]) -> Setup {
    let notifier = FakeNotifier::that(does);
    start_with(Arc::clone(&notifier), notify, |config| {
        notifier.put_in(config);
    })
}

fn start_with(
    notifier: Arc<FakeNotifier>,
    notify: &str,
    change: impl FnOnce(&mut Config),
) -> Setup {
    let home = TempHome::new();
    fs::create_dir_all(home.path().join("schedules")).unwrap();
    fs::write(home.path().join("schedules/backup.yaml"), FAILS).unwrap();
    fs::write(home.path().join("settings.yaml"), notify).unwrap();
    let takod = TestTakod::start_in(home, |config| {
        config.app_rule = AppRule::ThisProcess;
        change(config);
    });
    let app = takod.connect_as(ClientKind::App);
    Setup {
        takod,
        app,
        notifier,
    }
}

fn backup() -> ScheduleId {
    ScheduleId {
        repo: None,
        name: "backup".to_string(),
    }
}

impl Setup {
    fn fail(&self) -> RunId {
        let of_the_backup = ScheduleParams { schedule: backup() };
        let run = self.app.run_schedule_now(&of_the_backup).unwrap().run;
        let started = Instant::now();
        while self.is_running(&run) {
            assert!(started.elapsed() < WAIT, "the schedule never ended");
            thread::sleep(POLL);
        }
        run
    }

    fn is_running(&self, run: &RunId) -> bool {
        let of_the_backup = ScheduleParams { schedule: backup() };
        let runs = self.app.list_schedule_runs(&of_the_backup).unwrap().runs;
        let run = runs.iter().find(|one| one.id == *run);
        run.is_none_or(|run| !run.outcome.has_failed())
    }

    fn until_can_post_is(&self, wanted: CanPost) {
        let started = Instant::now();
        while self.app.can_post_notifications().unwrap().can_post != wanted {
            assert!(started.elapsed() < WAIT, "it never was {wanted:?}");
            thread::sleep(POLL);
        }
    }
}

#[test]
fn a_failed_schedule_notifies_you_until_you_look() {
    let setup = start("", &[]);
    assert_eq!(setup.notifier.times_opened(), 0);
    let run = setup.fail();

    let posted = setup.notifier.next();
    assert_eq!(posted.key.about(), Some(About::Schedule(backup())));
    assert_eq!(posted.title, "backup failed");
    assert_eq!(posted.text, "exit 3");
    assert_eq!(posted.level, NotificationLevel::Active);
    assert!(!posted.sound);
    assert_eq!(posted.button, Some(NotificationButton::AskAnAgent));
    setup.until_can_post_is(CanPost::Yes);

    let seen = ScheduleRunParams {
        schedule: backup(),
        run,
    };
    setup.app.saw_schedule_run(&seen).unwrap();
    setup.notifier.until_cleared(&posted.key);
}

#[test]
fn nothing_is_posted_while_tako_is_in_front() {
    let setup = start("", &[]);
    let in_front = |in_front| {
        let params = AppInFrontParams { in_front };
        setup.app.say_if_in_front(&params).unwrap();
    };
    in_front(true);
    setup.fail();
    setup.notifier.stays_quiet();
    in_front(false);
    setup.fail();
    assert_eq!(setup.notifier.next().title, "backup failed");
}

#[test]
fn your_settings_say_where_a_notification_goes_and_how() {
    let quiet = start("notify:\n    schedule_fails: in-tako\n", &[]);
    quiet.fail();
    quiet.notifier.stays_quiet();
    assert_eq!(quiet.notifier.times_opened(), 0);

    let loud = start("notify:\n    focus: false\n    sound: true\n", &[]);
    loud.fail();
    let posted = loud.notifier.next();
    assert_eq!(posted.level, NotificationLevel::TimeSensitive);
    assert!(posted.sound);
}

#[test]
fn takod_stops_asking_after_macos_says_no() {
    let setup = start("", &[Does::SaysNo]);
    setup.fail();
    setup.until_can_post_is(CanPost::No);
    setup.fail();
    setup.notifier.stays_quiet();
    assert_eq!(setup.notifier.times_opened(), 1);
}

#[test]
fn takod_opens_the_notifier_again_when_it_crashes() {
    let setup = start("", &[Does::Crashes, Does::Posts]);
    setup.fail();
    assert_eq!(setup.notifier.next().title, "backup failed");
    assert_eq!(setup.notifier.times_opened(), 2);
}

#[test]
fn a_notification_waits_for_the_next_one_when_the_notifier_crashes_twice() {
    let setup = start("", &[Does::Crashes, Does::Crashes, Does::Posts]);
    setup.fail();
    setup.notifier.stays_quiet();
    setup.fail();
    assert_eq!(setup.notifier.next().title, "backup failed");
    assert_eq!(setup.notifier.times_opened(), 3);
}

#[test]
fn a_build_with_no_notifier_keeps_everything_in_tako() {
    let setup = start_with(FakeNotifier::that(&[]), "", |_| {});
    setup.fail();
    setup.until_can_post_is(CanPost::NoNotifier);
}

#[test]
fn the_app_cant_take_your_notifications_and_the_notifier_cant_do_what_the_app_does() {
    let setup = start("", &[]);
    let listens = setup.app.listen_for_notifications();
    assert_eq!(rpc_error(listens).code, code::ONLY_THE_APP);
    let notifier = setup.takod.connect_as(ClientKind::Notifier);
    let lists = notifier.call_as_app::<Value>(method::TERMINAL_LIST, &Empty {});
    assert_eq!(rpc_error(lists).code, code::ONLY_THE_APP);
    notifier.listen_for_notifications().unwrap();
}

#[test]
fn a_guess_that_waits_notifies_you_until_you_answer() {
    let works = turn("", "Added retry.");
    let writer = Actor {
        name: "writer",
        fields: "tools: [read, edit]",
        turns: &works,
    };
    let test = LoopTest::prepare_changed(
        repo_with_readme("# api\n"),
        CoachTimes::default(),
        |config| config.notifier_rule = AppRule::ThisProcess,
        FAKE_AGENT,
        GUESSES,
        &[writer],
    );
    let app = &test.arms.app;
    let notify = SettingsSetParams {
        key: vec!["notify".to_string(), "guess_waits".to_string()],
        value: json!("notification"),
        shown: Value::Null,
    };
    app.set_setting(&notify).unwrap();
    let notifier = FakeNotifier::that(&[]);
    notifier.starts_by_itself(test.home.socket_path());
    test.arms.start("writer", "/ship Add retry.");

    let posted = notifier.next();
    let session = test.arms.session.clone();
    assert_eq!(posted.key.about(), Some(About::Session(session.clone())));
    assert_eq!(posted.text, "Your guess waits");
    let task = test.until_task(|task| task.open_guess().is_some()).task;
    let skips = TaskAnswerParams {
        session,
        task,
        reply: GuessReply::DontKnow,
        seconds: 9,
    };
    app.answer_guess(&skips).unwrap();
    notifier.until_cleared(&posted.key);
}
