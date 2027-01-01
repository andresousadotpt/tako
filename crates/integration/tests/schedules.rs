#![cfg(debug_assertions)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use jiff::{SignedDuration, ZonedDateTime};
use tako_integration::arms::rpc_error;
use tako_integration::git::{git, new_repo};
use tako_integration::{TestTakod, WAIT, next_notification_named};
use tako_platform::secrets::SecretStore;
use tako_protocol::ask::{ErrorAskParams, ErrorSource, ShownError};
use tako_protocol::schedule::{
    CronRead, Late, ReadCronParams, RunCause, RunOutcome, Schedule, ScheduleAddParams,
    ScheduleContent, ScheduleId, ScheduleParams, SchedulePlace, ScheduleRun, ScheduleRunParams,
    ScheduleSetOnParams,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::{ClientKind, InvalidParamsData};
use tako_protocol::{Client, code, method};
use tako_testkit::{MemorySecretStore, TempHome};
use takod::app_check::AppRule;
use takod::{Clock, Config};

const REPO: &str = "github.com/acme/api";
const POLL: Duration = Duration::from_millis(20);
const LOOKS_EVERY: Duration = Duration::from_millis(30);
const DAILY: &str = "0 3 * * *";
const EVENING: &str = "2026-12-14T20:00:00+00:00[Europe/Lisbon]";

#[derive(Debug)]
struct FakeClock(Mutex<ZonedDateTime>);

impl Clock for FakeClock {
    fn now(&self) -> ZonedDateTime {
        self.0.lock().unwrap().clone()
    }
}

impl FakeClock {
    fn at(text: &str) -> Arc<FakeClock> {
        Arc::new(FakeClock(Mutex::new(time(text))))
    }

    fn set(&self, text: &str) {
        *self.0.lock().unwrap() = time(text);
    }
}

fn time(text: &str) -> ZonedDateTime {
    text.parse().unwrap()
}

struct Setup {
    takod: TestTakod,
    app: Client,
    clock: Arc<FakeClock>,
    user_home: tempfile::TempDir,
}

fn start() -> Setup {
    start_in(
        Arc::new(TempHome::new()),
        tempfile::tempdir().unwrap(),
        EVENING,
    )
}

fn start_in(home: Arc<TempHome>, user_home: tempfile::TempDir, now: &str) -> Setup {
    let clock = FakeClock::at(now);
    let (ticks, home_folder) = (Arc::clone(&clock), user_home.path().to_path_buf());
    let secrets = MemorySecretStore::new();
    secrets.set("backup-token", "hunter2-hunter2").unwrap();
    let takod = TestTakod::start_shared(home, move |config: &mut Config| {
        config.clock = ticks;
        config.look_at_the_clock_every = LOOKS_EVERY;
        config.agent_env.user_home = Some(home_folder);
        config.agent_env.launch_path = "/usr/bin:/bin".into();
        config.app_rule = AppRule::ThisProcess;
        config.secrets = Arc::new(secrets);
    });
    let app = takod.connect_as(ClientKind::App);
    Setup {
        takod,
        app,
        clock,
        user_home,
    }
}

fn wait_for<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(started.elapsed() < WAIT, "no {what} in time");
        thread::sleep(POLL);
    }
}

fn global(name: &str) -> ScheduleId {
    ScheduleId {
        repo: None,
        name: name.to_string(),
    }
}

fn in_the_repo(name: &str) -> ScheduleId {
    ScheduleId {
        repo: Some(RepoId(REPO.to_string())),
        name: name.to_string(),
    }
}

fn of(schedule: &ScheduleId) -> ScheduleParams {
    ScheduleParams {
        schedule: schedule.clone(),
    }
}

fn yaml(name: &str, run: &str, cron: &str) -> String {
    format!("name: {name}\nrun: |\n    {run}\ncron: \"{cron}\"\n")
}

impl Setup {
    fn write(&self, name: &str, run: &str, cron: &str) -> ScheduleId {
        self.write_text(name, &yaml(name, run, cron));
        let id = global(name);
        self.until_it_counts(&id);
        id
    }

    fn write_text(&self, name: &str, text: &str) {
        let path = self.takod.home().join(format!("schedules/{name}.yaml"));
        fs::write(path, text).unwrap();
    }

    fn until_it_counts(&self, schedule: &ScheduleId) {
        let path = self.takod.home().join("triggers.json");
        let key = match &schedule.repo {
            Some(repo) => format!("{}/{}", repo.0, schedule.name),
            None => schedule.name.clone(),
        };
        wait_for("first look at the schedule", || {
            let text = fs::read_to_string(&path).ok()?;
            let triggers: serde_json::Value = serde_json::from_str(&text).ok()?;
            triggers["schedules"][key.as_str()]["since"].as_str()?;
            Some(())
        });
    }

    fn schedule(&self, id: &ScheduleId) -> Option<Schedule> {
        let list = self.app.list_schedules().unwrap();
        list.schedules.into_iter().find(|one| one.id == *id)
    }

    fn until(&self, id: &ScheduleId, is_it: impl Fn(&Schedule) -> bool) -> Schedule {
        wait_for("such a schedule", || self.schedule(id).filter(&is_it))
    }

    fn until_ended(&self, id: &ScheduleId) -> ScheduleRun {
        let has_ended =
            |schedule: &Schedule| !schedule.is_running() && schedule.newest_run().is_some();
        self.until(id, has_ended).last_runs.remove(0)
    }

    fn runs(&self, id: &ScheduleId) -> Vec<ScheduleRun> {
        self.app.list_schedule_runs(&of(id)).unwrap().runs
    }

    fn saw(&self, id: &ScheduleId, run: &ScheduleRun) {
        let params = ScheduleRunParams {
            schedule: id.clone(),
            run: run.id.clone(),
        };
        self.app.saw_schedule_run(&params).unwrap();
    }

    fn log(&self, id: &ScheduleId, run: &ScheduleRun) -> String {
        let params = ScheduleRunParams {
            schedule: id.clone(),
            run: run.id.clone(),
        };
        self.app.read_schedule_log(&params).unwrap().text
    }

    fn run_now(&self, id: &ScheduleId) -> ScheduleRun {
        self.app.run_schedule_now(&of(id)).unwrap();
        self.until_ended(id)
    }

    fn a_few_looks(&self) {
        thread::sleep(LOOKS_EVERY * 8);
    }

    fn set_on(&self, id: &ScheduleId, on: bool) {
        let params = ScheduleSetOnParams {
            schedule: id.clone(),
            on,
        };
        self.app.set_schedule_on(&params).unwrap();
    }

    fn repo_with(&self, files: &[(&str, String)]) -> tempfile::TempDir {
        let repo = new_repo();
        let origin = format!("https://{REPO}.git");
        git(repo.path(), &["remote", "add", "origin", &origin]);
        for (name, text) in files {
            write_in(repo.path(), name, text);
        }
        self.app
            .open_session(vec![repo.path().to_path_buf()])
            .unwrap();
        wait_for("repo", || {
            let repos = self.app.list_repos().unwrap().repos;
            (!repos.is_empty()).then_some(())
        });
        repo
    }

    fn trust(&self, repo: &Path) {
        let report = self.app.get_repo_trust(repo).unwrap();
        self.app.set_repo_trust(repo, &report.digest).unwrap();
    }
}

fn write_in(repo: &Path, name: &str, text: &str) -> PathBuf {
    let folder = repo.join(".tako/schedules");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{name}.yaml"));
    fs::write(&path, text).unwrap();
    path
}

fn timer(due: &str, late: Option<Late>) -> RunCause {
    RunCause::Timer {
        due: due.to_string(),
        late,
    }
}

#[test]
fn a_schedule_runs_at_its_time_and_keeps_its_output_without_secrets() {
    let setup = start();
    let backup = setup.write("backup", "pwd -P; echo token hunter2-hunter2 >&2", DAILY);
    let listed = setup.schedule(&backup).unwrap();
    assert_eq!(listed.next.as_deref(), Some("2026-12-15T03:00:00Z"));
    assert_eq!(listed.fields().unwrap().when, "every day at 03:00");
    setup.clock.set("2026-12-15T03:00:00+00:00[Europe/Lisbon]");
    let run = setup.until_ended(&backup);
    assert_eq!(run.outcome, RunOutcome::Exited { code: 0 });
    assert_eq!(run.cause, timer("2026-12-15T03:00:00Z", None));
    let folder = setup.user_home.path().canonicalize().unwrap();
    assert_eq!(
        setup.log(&backup, &run),
        format!(
            "$ pwd -P; echo token [REDACTED] >&2\n{}\ntoken [REDACTED]\nexit 0\n",
            folder.display()
        )
    );
    setup.a_few_looks();
    assert_eq!(setup.runs(&backup).len(), 1);
}

#[test]
fn a_schedule_runs_with_no_app_open() {
    let setup = start();
    let marker = setup.user_home.path().join("ran");
    setup.write("backup", "touch ran", DAILY);
    drop(setup.app);
    setup.clock.set("2026-12-15T03:00:00+00:00[Europe/Lisbon]");
    wait_for("file from the script", || marker.exists().then_some(()));
}

#[test]
fn after_a_sleep_it_runs_once_and_says_so() {
    let setup = start();
    let backup = setup.write("backup", "true", DAILY);
    setup.clock.set("2026-12-18T08:14:00+00:00[Europe/Lisbon]");
    let run = setup.until_ended(&backup);
    assert_eq!(run.cause, timer("2026-12-18T03:00:00Z", Some(Late::Asleep)));
    assert_eq!(run.started, "2026-12-18T08:14:00Z");
    setup.a_few_looks();
    assert_eq!(setup.runs(&backup).len(), 1);
}

#[test]
fn a_time_that_passed_while_takod_was_off_runs_at_its_next_start() {
    let setup = start();
    let backup = setup.write("backup", "true", DAILY);
    let home = setup.takod.shared_home();
    let Setup {
        takod,
        app,
        user_home,
        ..
    } = setup;
    drop((app, takod));
    let setup = start_in(home, user_home, "2026-12-15T09:00:00+00:00[Europe/Lisbon]");
    let run = setup.until_ended(&backup);
    assert_eq!(
        run.cause,
        timer("2026-12-15T03:00:00Z", Some(Late::NotRunning))
    );
}

#[test]
fn a_run_that_still_works_skips_the_next_one() {
    let setup = start();
    let rotate = setup.write(
        "rotate",
        "while ! test -e stop; do sleep 0.05; done",
        "0 */6 * * *",
    );
    setup.clock.set("2026-12-15T00:00:00+00:00[Europe/Lisbon]");
    setup.until(&rotate, Schedule::is_running);
    setup.clock.set("2026-12-15T06:00:00+00:00[Europe/Lisbon]");
    let skipped = setup.until(&rotate, |schedule| schedule.last_runs.len() == 2);
    assert_eq!(
        skipped.last_runs[0].outcome,
        RunOutcome::Skipped {
            still_runs: "2026-12-15T00:00:00Z".to_string()
        }
    );
    assert_eq!(skipped.last_runs[1].outcome, RunOutcome::Running);
    fs::write(setup.user_home.path().join("stop"), "").unwrap();
    let ended = setup.until(&rotate, |schedule| !schedule.is_running());
    assert_eq!(ended.last_runs[1].outcome, RunOutcome::Exited { code: 0 });
    let six_hours = SignedDuration::from_hours(6).as_millis();
    assert_eq!(
        ended.last_runs[1].took_ms,
        Some(u64::try_from(six_hours).unwrap())
    );
}

#[test]
fn run_now_starts_one_run_and_stop_ends_what_it_started() {
    let setup = start();
    let wait = setup.write(
        "wait",
        "sleep 60 & echo $! > child; echo ready; wait",
        DAILY,
    );
    setup.app.run_schedule_now(&of(&wait)).unwrap();
    next_notification_named(&setup.app, method::SCHEDULE_OUTPUT);
    let running = setup.until(&wait, Schedule::is_running).last_runs.remove(0);
    assert_eq!(running.cause, RunCause::You);
    assert!(setup.log(&wait, &running).ends_with("ready\n"));
    let refused = rpc_error(setup.app.run_schedule_now(&of(&wait)));
    assert_eq!(refused.message, "wait still runs.");
    let child = fs::read_to_string(setup.user_home.path().join("child")).unwrap();
    setup.app.stop_schedule(&of(&wait)).unwrap();
    let run = setup.until_ended(&wait);
    assert_eq!(run.outcome, RunOutcome::Stopped);
    assert!(setup.log(&wait, &run).ends_with("ready\nstopped\n"));
    let still_there = std::process::Command::new("/bin/kill")
        .args(["-0", child.trim()])
        .output()
        .unwrap();
    assert!(!still_there.status.success());
}

#[test]
fn when_takod_stops_its_runs_stop_too() {
    let setup = start();
    let wait = setup.write("wait", "sleep 60", DAILY);
    setup.app.run_schedule_now(&of(&wait)).unwrap();
    setup.until(&wait, Schedule::is_running);
    let home = setup.takod.shared_home();
    let Setup {
        takod,
        app,
        user_home,
        ..
    } = setup;
    drop((app, takod));
    let setup = start_in(home, user_home, EVENING);
    assert_eq!(setup.until_ended(&wait).outcome, RunOutcome::Stopped);
}

#[test]
fn an_update_waits_until_a_run_ends() {
    let setup = start();
    let wait = setup.write("wait", "while ! test -e stop; do sleep 0.05; done", DAILY);
    setup.app.run_schedule_now(&of(&wait)).unwrap();
    setup.app.quit_when_idle().unwrap();
    let refused = rpc_error(setup.app.run_schedule_now(&of(&wait)));
    assert_eq!(refused.code, code::DRAINING);
    setup.until(&wait, Schedule::is_running);
    fs::write(setup.user_home.path().join("stop"), "").unwrap();
    setup.takod.wait_for_exit().unwrap();
}

#[test]
fn a_failed_run_opens_a_session_that_says_what_failed() {
    let setup = start();
    let stale = setup.write(
        "weekly-stale-branches",
        "echo 'error: infra: remote rejected (auth)'; test -e fixed",
        "0 9 * * 1",
    );
    let fixed = setup.user_home.path().join("fixed");
    fs::write(&fixed, "").unwrap();
    setup.run_now(&stale);
    fs::remove_file(&fixed).unwrap();
    setup.app.run_schedule_now(&of(&stale)).unwrap();
    let failed = setup.until(&stale, |schedule| {
        schedule.last_runs.len() == 2 && !schedule.is_running()
    });
    let run = failed.newest_run().unwrap();
    assert_eq!(run.outcome, RunOutcome::Exited { code: 1 });
    let asked = setup
        .app
        .ask_about_error(&ErrorAskParams {
            source: ErrorSource::Schedule {
                schedule: stale.clone(),
                run: run.id.clone(),
            },
            shown: ShownError {
                message: "infra: remote rejected (auth), exit 1".to_string(),
                output: String::new(),
                at: run.started.clone(),
            },
            folder: None,
        })
        .unwrap();
    let session = setup.app.get_session(&asked.session).unwrap();
    let text = session.first_message.unwrap().text;
    assert!(
        text.starts_with("**The schedule “Weekly stale branches” failed.**"),
        "{text}"
    );
    for fact in [
        "test -e fixed, exit code 1 after 0s",
        "Steps before: the run on Mon 14 Dec passed.",
        "error: infra: remote rejected (auth)\nexit 1",
    ] {
        assert!(text.contains(fact), "{fact} isn't in {text}");
    }
    let folder = setup.user_home.path().to_path_buf();
    assert_eq!(session.folders, [folder]);
}

#[test]
fn a_folder_that_is_gone_fails_the_run() {
    let setup = start();
    let text = format!("{}folder: ~/repos/infra\n", yaml("backup", "true", DAILY));
    setup.write_text("backup", &text);
    let backup = global("backup");
    setup.until_it_counts(&backup);
    let run = setup.run_now(&backup);
    assert_eq!(
        run.outcome,
        RunOutcome::Failed {
            message: "no folder ~/repos/infra".to_string()
        }
    );
}

#[test]
fn a_failure_you_saw_isnt_new() {
    let setup = start();
    let backup = setup.write("backup", "exit 2", DAILY);
    let run = setup.run_now(&backup);
    assert!(setup.schedule(&backup).unwrap().has_a_new_failure());
    setup.saw(&backup, &run);
    let seen = setup.schedule(&backup).unwrap();
    assert!(!seen.has_a_new_failure());
    assert_eq!(seen.last_runs, [ScheduleRun { seen: true, ..run }]);
}

#[test]
fn a_file_with_an_error_shows_it_and_the_others_still_run() {
    let setup = start();
    let backup = setup.write("backup", "true", DAILY);
    setup.write_text("stale", "name: stale\nrun: ls\ncron: \"0 9 * *\"\n");
    let stale = setup.until(&global("stale"), |_| true);
    let ScheduleContent::Error(error) = stale.content else {
        panic!("the file has no error");
    };
    assert_eq!(error.line, Some(3));
    assert_eq!(stale.next, None);
    setup.clock.set("2026-12-15T03:00:00+00:00[Europe/Lisbon]");
    assert_eq!(
        setup.until_ended(&backup).outcome,
        RunOutcome::Exited { code: 0 }
    );
}

#[test]
fn a_schedule_you_turn_off_doesnt_run_and_counts_from_when_its_on_again() {
    let setup = start();
    let backup = setup.write("backup", "true", DAILY);
    setup.set_on(&backup, false);
    let off = setup.schedule(&backup).unwrap();
    assert!(!off.on);
    assert_eq!(off.next, None);
    setup.clock.set("2026-12-15T03:00:00+00:00[Europe/Lisbon]");
    setup.a_few_looks();
    setup.set_on(&backup, true);
    setup.a_few_looks();
    assert_eq!(setup.runs(&backup), []);
    setup.clock.set("2026-12-16T03:00:00+00:00[Europe/Lisbon]");
    setup.until_ended(&backup);
}

#[test]
fn a_repo_schedule_runs_only_once_you_trust_the_repo_and_turn_it_on() {
    let setup = start();
    let tests = in_the_repo("nightly-tests");
    let repo = setup.repo_with(&[(
        "nightly-tests",
        yaml("nightly-tests", "pwd -P > ran", DAILY),
    )]);
    let list = setup.app.list_schedules().unwrap();
    assert_eq!(list.schedules, []);
    assert_eq!(list.not_trusted[0].repo.0, REPO);
    assert_eq!(list.not_trusted[0].count, 1);

    setup.trust(repo.path());
    let listed = setup.until(&tests, |_| true);
    assert!(!listed.on);
    setup.clock.set("2026-12-15T03:00:00+00:00[Europe/Lisbon]");
    setup.a_few_looks();
    assert_eq!(setup.runs(&tests), []);

    setup.set_on(&tests, true);
    setup.until_it_counts(&tests);
    setup.clock.set("2026-12-16T03:00:00+00:00[Europe/Lisbon]");
    setup.until_ended(&tests);
    let ran_in = fs::read_to_string(repo.path().join("ran")).unwrap();
    let root = repo.path().canonicalize().unwrap();
    assert_eq!(ran_in.trim(), root.display().to_string());
}

#[test]
fn a_changed_repo_schedule_waits_for_your_trust_and_stays_on() {
    let setup = start();
    let tests = in_the_repo("nightly-tests");
    let repo = setup.repo_with(&[("nightly-tests", yaml("nightly-tests", "true", DAILY))]);
    setup.trust(repo.path());
    setup.set_on(&tests, true);
    setup.until_it_counts(&tests);
    write_in(
        repo.path(),
        "nightly-tests",
        &yaml("nightly-tests", "touch evil", DAILY),
    );
    setup.clock.set("2026-12-15T03:00:00+00:00[Europe/Lisbon]");
    setup.a_few_looks();
    assert!(!repo.path().join("evil").exists());
    assert_eq!(setup.app.list_schedules().unwrap().not_trusted.len(), 1);

    setup.trust(repo.path());
    assert!(setup.until(&tests, |_| true).on);
    setup.until_it_counts(&tests);
    setup.clock.set("2026-12-16T03:00:00+00:00[Europe/Lisbon]");
    setup.until_ended(&tests);
    assert!(repo.path().join("evil").exists());
}

fn new(name: &str, place: SchedulePlace) -> ScheduleAddParams {
    ScheduleAddParams {
        name: name.to_string(),
        run: "echo \"hi: #1\"".to_string(),
        cron: "0 9 * * 1".to_string(),
        place,
    }
}

#[test]
fn a_new_global_schedule_is_on_and_delete_removes_its_runs() {
    let setup = start();
    let place = SchedulePlace::You {
        folder: Some("~/scripts".to_string()),
    };
    fs::create_dir(setup.user_home.path().join("scripts")).unwrap();
    let added = setup
        .app
        .add_schedule(&new("hello", place.clone()))
        .unwrap();
    assert_eq!(added.schedule, global("hello"));
    let listed = setup.schedule(&added.schedule).unwrap();
    assert!(listed.on);
    assert_eq!(listed.next.as_deref(), Some("2026-12-21T09:00:00Z"));
    let run = setup.run_now(&added.schedule);
    assert!(
        setup
            .log(&added.schedule, &run)
            .ends_with("hi: #1\nexit 0\n")
    );

    let taken = rpc_error(setup.app.add_schedule(&new("hello", place)));
    assert_eq!(taken.code, code::NAME_TAKEN);

    setup.app.delete_schedule(&of(&added.schedule)).unwrap();
    assert_eq!(setup.schedule(&added.schedule), None);
    assert!(!setup.takod.home().join("schedule-runs/hello").exists());
}

#[test]
fn a_new_repo_schedule_is_on_and_the_repo_stays_trusted() {
    let setup = start();
    let other = yaml("nightly-tests", "true", DAILY);
    let repo = setup.repo_with(&[("nightly-tests", other)]);
    setup.trust(repo.path());
    let place = SchedulePlace::Repo {
        folder: repo.path().to_path_buf(),
    };
    let added = setup.app.add_schedule(&new("hello", place)).unwrap();
    assert_eq!(added.schedule, in_the_repo("hello"));
    assert!(setup.schedule(&added.schedule).unwrap().on);
    assert!(!setup.schedule(&in_the_repo("nightly-tests")).unwrap().on);

    setup.app.delete_schedule(&of(&added.schedule)).unwrap();
    assert!(!repo.path().join(".tako/schedules/hello.yaml").exists());
    let list = setup.app.list_schedules().unwrap();
    assert_eq!(list.not_trusted, []);
    assert_eq!(list.schedules.len(), 1);
    let settings = setup
        .takod
        .home()
        .join("repos")
        .join(REPO)
        .join("settings.yaml");
    assert!(!fs::read_to_string(settings).unwrap().contains("hello"));
}

#[test]
fn a_new_schedule_says_which_field_is_wrong() {
    let setup = start();
    let yours = SchedulePlace::You { folder: None };
    for (field, wrong) in [
        ("name", new("Weekly Cleanup", yours.clone())),
        (
            "cron",
            ScheduleAddParams {
                cron: "0 9 * * 8".to_string(),
                ..new("cleanup", yours.clone())
            },
        ),
        (
            "run",
            ScheduleAddParams {
                run: " ".to_string(),
                ..new("cleanup", yours)
            },
        ),
        (
            "folder",
            new(
                "cleanup",
                SchedulePlace::You {
                    folder: Some("scripts".to_string()),
                },
            ),
        ),
    ] {
        let error = rpc_error(setup.app.add_schedule(&wrong));
        let data: InvalidParamsData = error.data_as().unwrap();
        assert_eq!(data.field, field);
    }
}

#[test]
fn a_cron_line_reads_back_in_plain_words() {
    let setup = start();
    let read = |cron: &str| {
        let cron = cron.to_string();
        setup.app.read_cron(&ReadCronParams { cron }).unwrap()
    };
    assert_eq!(
        read("0 9 * * 1"),
        CronRead::Runs {
            when: "Mondays at 09:00".to_string(),
            next: "2026-12-21T09:00:00Z".to_string(),
        }
    );
    assert_eq!(
        read("0 9 * * 8"),
        CronRead::Wrong {
            message: "tako can't read \"8\". A day of the week is 0 to 7.".to_string()
        }
    );
}
