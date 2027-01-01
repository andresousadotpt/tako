use std::time::Duration;

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use tako_protocol::CallError;
use tako_protocol::schedule::{Late, RunCause, RunOutcome, ScheduleId, ScheduleRun};
use tako_terminal::visible;

use crate::labels::push::with_a_capital;

pub const TITLE: &str = "Schedules";
pub const WHAT_IT_IS: &str =
    "Scripts that run at set times, with the same steps every time. Bots have their own page.";
pub const PLUS_SCHEDULE: &str = "+ Schedule";
pub const UNDER_THE_LIST: &str = "Every error in tako has Ask an agent: a failed schedule, a crashed bot, a failed tako check or push, an index that stopped. It opens a session in that folder with the debug loop, and the first message is already written.";
pub const NONE_YET: &str = "No schedules yet";
pub const WHAT_ONE_DOES: [&str; 2] = [
    "A schedule runs the same script at set times, like cron.",
    "For a goal that needs judgment, use a bot.",
];
pub const NEW_SCHEDULE: &str = "New schedule";
pub const CANT_LIST: &str = "tako can't list your schedules";
pub const SHARED: &str = "shared, in .tako/schedules";
pub const READ_IT_FIRST: &str =
    "It runs as you, with no sandbox. Read the script before you turn it on.";
pub const OFF_UNTIL_YOU_TRUST: &str = "They stay off until you trust its config.";
pub const RUN_NOW: &str = "Run now";
pub const STOP: &str = "Stop";
pub const OFF: &str = "Off";
pub const TURN_OFF: &str = "Turn off";
pub const TURN_ON: &str = "Turn on";
pub const DELETE_IT: &str = "Delete…";
pub const DELETE: &str = "Delete";
pub const CANCEL: &str = "Cancel";
pub const CREATE: &str = "Create";
pub const MORE: &str = "⋯";
pub const MORE_ABOUT_IT: &str = "More";
pub const COSTS_NO_TOKENS: &str = "A script that runs at set times. It costs no tokens.";
pub const NAME: &str = "Name";
pub const COMMAND: &str = "Command";
pub const WHEN: &str = "When";
pub const WHERE: &str = "Where";
pub const ON: &str = "on";
pub const AT: &str = "at";
pub const ONLY_FOR_ME: &str = "Only for me";
pub const RUNS_IN: &str = "~/.tako/schedules. It runs in";
pub const SHARED_WITH_YOUR_TEAM: &str = ".tako/schedules, shared with your team";
pub const HOME: &str = "~";
pub const A_TIME_LOOKS_LIKE: &str = "A time looks like 09:00.";
pub const NO_RUNS_YET: &str = "No runs yet.";
pub const SHOW_ALL_RUNS: &str = "Show all runs";
pub const RUNNING: &str = "Running";
pub const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

const LONGEST_REASON: usize = 200;
const ERROR_PREFIX: &str = "error:";

pub fn failed(schedules: usize) -> String {
    format!("{schedules} failed")
}

pub fn count(schedules: usize) -> String {
    match schedules {
        1 => "1 schedule".to_string(),
        many => format!("{many} schedules"),
    }
}

pub fn title(schedule: &ScheduleId) -> String {
    let name = visible(&schedule.shown_name());
    match schedule.repo {
        Some(_) => name,
        None => format!("{name} (global)"),
    }
}

pub fn repo_has(repo: &str, schedules: usize) -> String {
    format!("{repo} has {}", count(schedules))
}

pub fn first_line(command: &str) -> String {
    visible(command.trim().lines().next().unwrap_or_default())
}

pub fn show_all(runs: usize) -> String {
    format!("Show all {runs} runs")
}

pub fn cant_read(file: &str) -> String {
    format!("tako can't read {file}")
}

pub fn in_your_zone(at: &str, zone: &TimeZone) -> Option<ZonedDateTime> {
    let at: Timestamp = at.parse().ok()?;
    Some(at.to_zoned_datetime(zone.clone()))
}

fn time_of(at: &ZonedDateTime) -> String {
    at.strftime("%H:%M").to_string()
}

fn day_of(at: &ZonedDateTime) -> String {
    at.strftime("%a %-d %b").to_string()
}

fn is_same_day(one: &ZonedDateTime, other: &ZonedDateTime) -> bool {
    one.date() == other.date()
}

fn with_zones(at: &str, now: &ZonedDateTime, say: impl Fn(&ZonedDateTime) -> String) -> String {
    match in_your_zone(at, now.time_zone()) {
        Some(at) => say(&at),
        None => visible(at),
    }
}

pub fn started(at: &str, now: &ZonedDateTime) -> String {
    with_zones(at, now, |at| {
        if is_same_day(at, now) {
            format!("Today {}", time_of(at))
        } else {
            format!("{} {}", day_of(at), time_of(at))
        }
    })
}

fn on_a_day(at: &str, now: &ZonedDateTime) -> String {
    with_zones(at, now, |at| {
        if is_same_day(at, now) {
            format!("today at {}", time_of(at))
        } else {
            format!("on {} at {}", day_of(at), time_of(at))
        }
    })
}

pub fn next(at: &str, now: &ZonedDateTime) -> String {
    with_zones(at, now, |at| {
        let hours = at.timestamp().duration_since(now.timestamp()).as_hours();
        let when = match hours {
            ..24 => time_of(at),
            24..144 => at.strftime("%a").to_string(),
            _ => at.strftime("%-d %b").to_string(),
        };
        format!("next {when}")
    })
}

pub fn the_first_one_is(at: &str, now: &ZonedDateTime) -> String {
    format!("{NO_RUNS_YET} The first one is {}.", on_a_day(at, now))
}

pub fn when_it_runs(when: &str, next: &str, now: &ZonedDateTime) -> String {
    let next = with_zones(next, now, |at| {
        if is_same_day(at, now) {
            format!("today at {}", time_of(at))
        } else {
            day_of(at)
        }
    });
    format!("{}. Next: {next}.", with_a_capital(when))
}

pub fn about_the_run(run: &ScheduleRun, now: &ZonedDateTime) -> Option<String> {
    let started = |at: &str| {
        with_zones(at, now, |at| {
            if is_same_day(at, now) {
                time_of(at)
            } else {
                format!("{} {}", day_of(at), time_of(at))
            }
        })
    };
    let first = match (&run.outcome, &run.cause) {
        (RunOutcome::Skipped { still_runs }, _) => Some(format!(
            "Skipped: the {} run still works",
            started(still_runs)
        )),
        (RunOutcome::Stopped, _) => Some("Stopped".to_string()),
        (_, RunCause::You) => Some("You started it".to_string()),
        (
            _,
            RunCause::Timer {
                due,
                late: Some(late),
            },
        ) => Some(why_late(*late, due, now)),
        (RunOutcome::Running, _) => Some(RUNNING.to_string()),
        _ => None,
    };
    let lost = run
        .lost_output
        .then(|| "tako couldn't keep its output".to_string());
    let notes: Vec<String> = first.into_iter().chain(lost).collect();
    (!notes.is_empty()).then(|| notes.join(" · "))
}

fn why_late(late: Late, due: &str, now: &ZonedDateTime) -> String {
    let due = with_zones(due, now, |due| {
        if is_same_day(due, now) {
            format!("at {}", time_of(due))
        } else {
            format!("on {} at {}", day_of(due), time_of(due))
        }
    });
    match late {
        Late::Asleep => format!("The Mac was asleep {due}"),
        Late::NotRunning => format!("tako wasn't running {due}"),
    }
}

pub fn how_it_ended(run: &ScheduleRun, now: &ZonedDateTime) -> Option<String> {
    let took = run
        .took_ms
        .map(|took| duration(Duration::from_millis(took)));
    match &run.outcome {
        RunOutcome::Running => in_your_zone(&run.started, now.time_zone()).map(|started| {
            let so_far = now.timestamp().duration_since(started.timestamp());
            duration(so_far.unsigned_abs())
        }),
        RunOutcome::Exited { code } => {
            let code = format!("exit {code}");
            Some(took.map_or(code.clone(), |took| format!("{code} · {took}")))
        }
        RunOutcome::Failed { .. } => Some("failed".to_string()),
        RunOutcome::Stopped => took,
        RunOutcome::Skipped { .. } => None,
    }
}

pub fn duration(time: Duration) -> String {
    let seconds = time.as_secs();
    let (minutes, hours, days) = (seconds / 60, seconds / 3600, seconds / 86400);
    match seconds {
        ..60 => format!("{seconds}s"),
        60..3600 => format!("{minutes}m {}s", seconds % 60),
        3600..86400 => format!("{hours}h {}m", minutes % 60),
        _ => format!("{days}d {}h", hours % 24),
    }
}

pub fn why_it_failed(run: &ScheduleRun, log: &str) -> String {
    match &run.outcome {
        RunOutcome::Exited { code } => match last_words(log) {
            Some(words) => format!("{words}, exit {code}"),
            None => format!("exit {code}"),
        },
        RunOutcome::Failed { message } => visible(message),
        RunOutcome::Running | RunOutcome::Stopped | RunOutcome::Skipped { .. } => String::new(),
    }
}

fn last_words(log: &str) -> Option<String> {
    let before_the_exit = log.trim_end().rsplit_once('\n')?.0;
    let after_the_command = before_the_exit.split_once('\n')?.1;
    let line = after_the_command
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let is_an_error = line
        .get(..ERROR_PREFIX.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(ERROR_PREFIX));
    let words = if is_an_error {
        line[ERROR_PREFIX.len()..].trim()
    } else {
        line
    };
    let shown = visible(words);
    Some(if shown.chars().count() > LONGEST_REASON {
        let cut: String = shown.chars().take(LONGEST_REASON).collect();
        format!("{cut}…")
    } else {
        shown
    })
}

pub fn failed_on(run: &ScheduleRun, why: &str, now: &ZonedDateTime) -> String {
    format!("Failed {}: {why}", on_a_day(&run.started, now))
}

pub fn cant_do(what: &str, error: &CallError) -> String {
    format!("tako can't {what}: {error}")
}

pub fn delete_question(schedule: &ScheduleId) -> String {
    format!("Delete {}?", visible(&schedule.shown_name()))
}

pub fn what_delete_removes(repo: Option<&str>) -> String {
    match repo {
        Some(repo) => format!(
            "This removes the file from {repo}, and the runs tako kept. Your team still has it until you push."
        ),
        None => "This removes the file and the runs tako kept.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::schedule::RunId;
    use tako_protocol::storage::RepoId;

    use super::*;

    fn now() -> ZonedDateTime {
        "2026-12-18T12:02:00+00:00[UTC]".parse().unwrap()
    }

    fn run(outcome: RunOutcome, cause: RunCause) -> ScheduleRun {
        ScheduleRun {
            id: RunId("one".to_string()),
            cause,
            started: "2026-12-18T06:00:00Z".to_string(),
            command: "./backup.sh".to_string(),
            folder: PathBuf::from("/repos/api"),
            outcome,
            took_ms: Some(4_200),
            lost_output: false,
            seen: false,
        }
    }

    fn due(at: &str, late: Option<Late>) -> RunCause {
        RunCause::Timer {
            due: at.to_string(),
            late,
        }
    }

    #[test]
    fn only_yours_say_global() {
        let mut schedule = ScheduleId {
            repo: None,
            name: "nightly-backup".to_string(),
        };
        assert_eq!(title(&schedule), "Nightly backup (global)");
        schedule.repo = Some(RepoId("github.com/acme/api".to_string()));
        assert_eq!(title(&schedule), "Nightly backup");
    }

    #[test]
    fn a_run_from_today_says_so() {
        assert_eq!(started("2026-12-18T08:14:00Z", &now()), "Today 08:14");
        assert_eq!(started("2026-12-14T09:00:00Z", &now()), "Mon 14 Dec 09:00");
    }

    #[test]
    fn the_next_time_gets_shorter_as_it_comes_closer() {
        for (at, says) in [
            ("2026-12-18T18:00:00Z", "next 18:00"),
            ("2026-12-19T03:00:00Z", "next 03:00"),
            ("2026-12-21T09:00:00Z", "next Mon"),
            ("2027-01-03T09:00:00Z", "next 3 Jan"),
        ] {
            assert_eq!(next(at, &now()), says);
        }
        assert_eq!(
            the_first_one_is("2026-12-21T09:00:00Z", &now()),
            "No runs yet. The first one is on Mon 21 Dec at 09:00."
        );
        assert_eq!(
            when_it_runs("Mondays at 09:00", "2026-12-21T09:00:00Z", &now()),
            "Mondays at 09:00. Next: Mon 21 Dec."
        );
        assert_eq!(
            when_it_runs("every hour", "2026-12-18T13:00:00Z", &now()),
            "Every hour. Next: today at 13:00."
        );
    }

    #[test]
    fn a_run_says_what_was_special_about_it() {
        let passed = RunOutcome::Exited { code: 0 };
        let skipped = RunOutcome::Skipped {
            still_runs: "2026-12-18T06:00:00Z".to_string(),
        };
        let morning = "2026-12-18T03:00:00Z";
        for (run, says) in [
            (run(passed.clone(), due(morning, None)), None),
            (
                run(passed.clone(), due(morning, Some(Late::Asleep))),
                Some("The Mac was asleep at 03:00"),
            ),
            (
                run(
                    passed.clone(),
                    due("2026-12-17T03:00:00Z", Some(Late::NotRunning)),
                ),
                Some("tako wasn't running on Thu 17 Dec at 03:00"),
            ),
            (
                run(skipped, due(morning, None)),
                Some("Skipped: the 06:00 run still works"),
            ),
            (
                run(RunOutcome::Running, due(morning, None)),
                Some("Running"),
            ),
            (
                run(RunOutcome::Running, RunCause::You),
                Some("You started it"),
            ),
            (run(RunOutcome::Stopped, RunCause::You), Some("Stopped")),
        ] {
            assert_eq!(about_the_run(&run, &now()).as_deref(), says);
        }
        let lost = ScheduleRun {
            lost_output: true,
            ..run(passed, RunCause::You)
        };
        assert_eq!(
            about_the_run(&lost, &now()).unwrap(),
            "You started it · tako couldn't keep its output"
        );
    }

    #[test]
    fn a_run_says_how_it_ended_or_how_long_it_works() {
        let ended = |outcome| how_it_ended(&run(outcome, RunCause::You), &now());
        assert_eq!(
            ended(RunOutcome::Exited { code: 1 }).unwrap(),
            "exit 1 · 4s"
        );
        assert_eq!(ended(RunOutcome::Running).unwrap(), "6h 2m");
        assert_eq!(ended(RunOutcome::Stopped).unwrap(), "4s");
    }

    #[test]
    fn a_duration_has_two_parts_at_most() {
        for (seconds, says) in [
            (4, "4s"),
            (65, "1m 5s"),
            (21_720, "6h 2m"),
            (100_000, "1d 3h"),
        ] {
            assert_eq!(duration(Duration::from_secs(seconds)), says);
        }
    }

    #[test]
    fn a_failure_shows_the_last_words_of_the_script() {
        let failed = run(RunOutcome::Exited { code: 1 }, RunCause::You);
        let why = |log: &str| why_it_failed(&failed, log);
        assert_eq!(
            why(
                "$ ts-node a.ts\nfetching 4 repos…\nerror: infra: remote rejected (auth)\n\nexit 1\n"
            ),
            "infra: remote rejected (auth), exit 1"
        );
        assert_eq!(why("$ false\nexit 1\n"), "exit 1");
        assert_eq!(why(""), "exit 1");
        let long = format!("$ x\n{}\nexit 1\n", "a".repeat(300));
        assert!(why(&long).ends_with("a…, exit 1"));
        assert_eq!(
            failed_on(&failed, "exit 1", &now()),
            "Failed today at 06:00: exit 1"
        );
    }

    #[test]
    fn a_command_shows_its_first_line() {
        assert_eq!(first_line("\ncd api\npnpm test\n"), "cd api");
    }
}
