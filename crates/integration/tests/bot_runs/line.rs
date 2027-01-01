use std::fs;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use tako_integration::WAIT;
use tako_integration::arms::rpc_error;
use tako_integration::clock::FakeClock;
use tako_integration::git::git;
use tako_protocol::bot::{BotId, BotRun, BotRunState, StartedBy};
use tako_protocol::schedule::Late;
use tako_protocol::types::ClientKind;

use super::{ABot, DONE, POLL, START, Setup, WAITS, id};

const AT_NINE: &str = "trigger:\n    cron: \"0 9 * * *\"\n";
const EVERY_HOUR: &str = "trigger:\n    cron: \"0 * * * *\"\n";
const OTHERS: [&str; 3] = ["emails", "issues", "news"];
const MOST_RUNS: usize = 50;

fn at(time: &str) -> String {
    format!("{time}:00+00:00[Europe/Lisbon]")
}

struct Timed {
    bot: ABot,
    clock: Arc<FakeClock>,
}

fn timed(trigger: &str, steps: &str) -> Timed {
    let clock = FakeClock::at(&at("2026-12-28T08:30"));
    let bot = ABot::with(Setup {
        steps: &format!("{START}{steps}"),
        bot: trigger,
        clock: Arc::clone(&clock) as _,
        ..Setup::default()
    });
    until("tako never saw the bot", || {
        let triggers = fs::read_to_string(bot.takod.home().join("triggers.json"));
        triggers.is_ok_and(|triggers| triggers.contains("fix-ci"))
    });
    Timed { bot, clock }
}

fn until(why_not: &str, mut is_so: impl FnMut() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < WAIT, "{why_not}");
        thread::sleep(POLL);
    }
}

fn due(run: &BotRun) -> (&str, Option<Late>) {
    match &run.started_by {
        StartedBy::Timer { due, late } => (due, *late),
        StartedBy::You => panic!("you started {}", run.run),
    }
}

impl Timed {
    fn its(&self, time: &str) {
        self.clock.set(&at(time));
    }

    fn waits_in_line(&self) -> bool {
        let listed = self.bot.app.list_bots().unwrap().bots;
        let own = listed.iter().find(|bot| bot.id == id());
        own.unwrap().waits_in_line
    }

    fn until_it_waits_in_line(&self) {
        until("it never waited", || self.waits_in_line());
    }

    fn add_others(&self) {
        for name in OTHERS {
            let path = self.bot.takod.home().join(format!("bots/{name}.md"));
            fs::write(path, format!("---\nname: {name}\n---\n\nWait.\n")).unwrap();
        }
    }
}

fn other(name: &str) -> BotId {
    BotId {
        repo: None,
        name: name.to_string(),
    }
}

#[test]
fn a_bot_starts_at_its_time_with_no_app() {
    let Timed { bot, clock } = timed(AT_NINE, DONE);
    let ABot {
        takod,
        app,
        repo,
        user_home,
        agent_folder,
    } = bot;
    drop(app);

    clock.set(&at("2026-12-28T09:00"));
    until("the bot never ran", || {
        takod.home().join("memory/fix-ci/episodes").exists()
    });

    let app = takod.connect_as(ClientKind::App);
    let bot = ABot {
        takod,
        app,
        repo,
        user_home,
        agent_folder,
    };
    let run = bot.until(|run| run.state == BotRunState::Done);
    assert_eq!(due(&run), ("2026-12-28T09:00:00Z", None));
    let goal = bot.requests("session/prompt").remove(0).to_string();
    let says = "This run was due on Monday, 2026-12-28 at 09:00.";
    assert!(goal.contains(says), "{goal}");
}

#[test]
fn a_bot_runs_once_after_a_sleep_of_days() {
    let timed = timed(AT_NINE, DONE);

    timed.its("2026-12-31T10:14");

    let run = timed.bot.until(|run| run.state == BotRunState::Done);
    assert_eq!(due(&run), ("2026-12-31T09:00:00Z", Some(Late::Asleep)));
    let goal = timed.bot.requests("session/prompt").remove(0).to_string();
    assert!(goal.contains("The Mac slept then."), "{goal}");
    timed.its("2026-12-31T10:15");
    timed.bot.until_no_bot_works();
    assert!(!timed.waits_in_line());
    assert_eq!(timed.bot.runs().len(), 1);
}

#[test]
fn what_comes_while_a_bot_works_waits_as_one_run() {
    let timed = timed(EVERY_HOUR, WAITS);
    timed.its("2026-12-28T09:00");
    timed.bot.until_it_has_a_prompt();
    timed.its("2026-12-28T10:00");
    timed.until_it_waits_in_line();
    timed.its("2026-12-28T11:00");
    let (code, listed) = timed.bot.tako(&["bot", "list"]);
    assert_eq!(code, tako::EXIT_OK);
    assert!(listed.contains("waits for its turn"), "{listed}");

    timed.bot.app.stop_bot(&id()).unwrap();

    let second = timed
        .bot
        .until(|run| due(run).0 == "2026-12-28T10:00:00Z" && run.state == BotRunState::Working);
    let runs = timed.bot.runs();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].run, second.run);
    assert_eq!(runs[1].state, BotRunState::Stopped);
}

#[test]
fn a_bot_with_no_file_leaves_the_line() {
    let timed = timed(EVERY_HOUR, WAITS);
    timed.its("2026-12-28T09:00");
    timed.bot.until_it_has_a_prompt();
    timed.its("2026-12-28T10:00");
    timed.until_it_waits_in_line();
    let home = timed.bot.takod.home();

    fs::remove_file(home.join("bots/fix-ci.md")).unwrap();

    until("it's still in line", || {
        let triggers = fs::read_to_string(home.join("triggers.json")).unwrap();
        !triggers.contains("fix-ci")
    });
    timed.bot.app.stop_bot(&id()).unwrap();
    timed.bot.until_no_bot_works();
    assert_eq!(timed.bot.runs().len(), 1);
}

#[test]
fn three_bots_work_at_a_time_and_the_next_one_waits() {
    let timed = timed(AT_NINE, WAITS);
    timed.add_others();
    for name in OTHERS {
        timed.bot.app.run_bot(&other(name)).unwrap();
    }
    timed.its("2026-12-28T09:00");
    timed.until_it_waits_in_line();
    let refused = rpc_error(timed.bot.app.run_bot(&id())).message;
    assert!(refused.starts_with("3 bots work already."), "{refused}");
    assert!(timed.bot.runs().is_empty());

    timed.bot.app.stop_bot(&other(OTHERS[1])).unwrap();

    let run = timed.bot.until(|run| run.state == BotRunState::Working);
    assert_eq!(due(&run), ("2026-12-28T09:00:00Z", None));
    assert!(!timed.waits_in_line());
}

#[test]
fn a_bot_that_cant_start_at_its_time_says_why() {
    let timed = timed(AT_NINE, DONE);
    fs::remove_dir_all(timed.bot.repo.path().join(".git")).unwrap();

    timed.its("2026-12-28T09:00");

    let run = timed.bot.until(|run| run.state == BotRunState::Failed);
    let why = run.why.unwrap();
    assert!(why.contains("isn't a git repo with a commit"), "{why}");
}

#[test]
fn an_old_run_goes_with_its_worktree_and_its_memory_stays() {
    let write = "    - write: { path: fix.txt, text: fixed }\n";
    let bot = ABot::with(Setup {
        steps: &format!("{START}{write}{DONE}"),
        clock: FakeClock::at(&at("2026-01-10T09:00")),
        ..Setup::default()
    });
    let oldest = bot.run_to_its_end();
    bot.until_no_bot_works();
    let sessions = bot.takod.home().join("sessions");
    let file = sessions.join(format!("{}.yaml", oldest.run));
    let text = fs::read_to_string(&file).unwrap();
    for number in 1..MOST_RUNS {
        let newer = format!("fix-ci-2026-02-10-{number:04}");
        let text = text
            .replace(&oldest.run.0, &newer)
            .replace(&oldest.started, &format!("2026-02-10T09:{number:02}:00Z"));
        fs::write(sessions.join(format!("{newer}.yaml")), text).unwrap();
    }
    let bot = bot.restarted(&format!("{START}{DONE}"));
    assert_eq!(bot.runs().len(), MOST_RUNS);
    let work = oldest.work.unwrap();
    assert!(work.folder.exists());

    bot.run_to_its_end();

    until("the oldest run stays", || !file.exists());
    until("its worktree stays", || !work.folder.exists());
    assert_eq!(bot.runs().len(), MOST_RUNS);
    let branch = work.branch.unwrap();
    let kept = git(bot.repo.path(), &["rev-parse", &branch]);
    assert_eq!(kept.trim(), work.commit.unwrap());
    let episode = bot.memory("episodes").join("2026-01-10-0900.md");
    assert!(episode.exists());
}
