mod words;

use croner::parser::{CronParser, FixedTimeRule, Seconds, Year};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

const PARTS: [Part; 5] = [
    Part {
        place: 0,
        takes: "A minute is 0 to 59.",
    },
    Part {
        place: 1,
        takes: "An hour is 0 to 23.",
    },
    Part {
        place: 2,
        takes: "A day of the month is 1 to 31.",
    },
    Part {
        place: 3,
        takes: "A month is 1 to 12.",
    },
    Part {
        place: 4,
        takes: "A day of the week is 0 to 7.",
    },
];
const ANY: &str = "*";

struct Part {
    place: usize,
    takes: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cron {
    line: String,
    times: croner::Cron,
}

impl Cron {
    pub fn parse(line: &str) -> Result<Cron, String> {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            return Err("The cron line is empty. Write one like 0 9 * * 1.".to_string());
        }
        if parts.len() != PARTS.len() {
            let count = match parts.len() {
                1 => "1 part".to_string(),
                count => format!("{count} parts"),
            };
            return Err(format!("{line:?} has {count}. A cron line has 5."));
        }
        if let Some(wrong) = PARTS.iter().find(|part| !part.reads(parts[part.place])) {
            let text = parts[wrong.place];
            return Err(format!("tako can't read {text:?}. {}", wrong.takes));
        }
        let line = parts.join(" ");
        let times = parse(&line).map_err(|error| format!("tako can't read {line:?}: {error}."))?;
        let cron = Cron { line, times };
        match cron.next_after(&Timestamp::UNIX_EPOCH.to_zoned_datetime(TimeZone::UTC)) {
            Some(_) => Ok(cron),
            None => Err(format!(
                "{:?} never comes. No month has that day.",
                cron.line
            )),
        }
    }

    pub fn line(&self) -> &str {
        &self.line
    }

    pub fn next_after(&self, time: &ZonedDateTime) -> Option<ZonedDateTime> {
        self.times.find_next_occurrence(time, false).ok()
    }

    pub fn last_until(&self, time: &ZonedDateTime) -> Option<ZonedDateTime> {
        self.times.find_previous_occurrence(time, true).ok()
    }

    pub fn words(&self) -> String {
        words::of(&self.line).unwrap_or_else(|| words::lowercase_start(&self.times.describe()))
    }
}

impl Part {
    fn reads(&self, text: &str) -> bool {
        let mut alone = [ANY; PARTS.len()];
        alone[self.place] = text;
        parse(&alone.join(" ")).is_ok()
    }
}

fn parse(line: &str) -> Result<croner::Cron, croner::errors::CronError> {
    CronParser::builder()
        .seconds(Seconds::Disallowed)
        .year(Year::Disallowed)
        .fixed_time_rule(FixedTimeRule::NoWildcard)
        .build()
        .parse(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> ZonedDateTime {
        text.parse().unwrap()
    }

    fn next(line: &str, after: &str) -> ZonedDateTime {
        Cron::parse(line).unwrap().next_after(&at(after)).unwrap()
    }

    fn error(line: &str) -> String {
        Cron::parse(line).unwrap_err()
    }

    #[test]
    fn says_which_part_is_wrong() {
        assert_eq!(
            error("0 9 * * 8"),
            "tako can't read \"8\". A day of the week is 0 to 7."
        );
        assert_eq!(
            error("60 9 * * 1"),
            "tako can't read \"60\". A minute is 0 to 59."
        );
        assert_eq!(
            error("0 24 * * 1"),
            "tako can't read \"24\". An hour is 0 to 23."
        );
        assert_eq!(
            error("0 0 32 * *"),
            "tako can't read \"32\". A day of the month is 1 to 31."
        );
        assert_eq!(
            error("0 0 1 may-foo *"),
            "tako can't read \"may-foo\". A month is 1 to 12."
        );
    }

    #[test]
    fn a_line_has_five_parts() {
        assert_eq!(
            error("0 9 * *"),
            "\"0 9 * *\" has 4 parts. A cron line has 5."
        );
        assert_eq!(
            error("0 0 9 * * 1"),
            "\"0 0 9 * * 1\" has 6 parts. A cron line has 5."
        );
        assert_eq!(error("@daily"), "\"@daily\" has 1 part. A cron line has 5.");
        assert_eq!(
            error("  "),
            "The cron line is empty. Write one like 0 9 * * 1."
        );
    }

    #[test]
    fn a_day_that_no_month_has_is_an_error() {
        assert_eq!(
            error("0 0 30 2 *"),
            "\"0 0 30 2 *\" never comes. No month has that day."
        );
        assert!(Cron::parse("0 0 29 2 *").is_ok());
    }

    #[test]
    fn finds_the_next_and_the_last_time() {
        let monday = "2026-12-21T09:00:00+00:00[Europe/Lisbon]";
        assert_eq!(
            next("0 9 * * 1", "2026-12-18T10:02:00+00:00[Europe/Lisbon]"),
            at(monday)
        );
        let cron = Cron::parse("0 9 * * 1").unwrap();
        assert_eq!(cron.last_until(&at(monday)), Some(at(monday)));
        assert_eq!(
            cron.last_until(&at("2026-12-28T08:59:59+00:00[Europe/Lisbon]")),
            Some(at(monday))
        );
    }

    #[test]
    fn a_time_that_the_clock_skips_runs_at_the_next_valid_one() {
        assert_eq!(
            next("30 1 * * *", "2026-03-28T12:00:00+00:00[Europe/Lisbon]"),
            at("2026-03-29T02:00:00+01:00[Europe/Lisbon]")
        );
    }

    #[test]
    fn a_time_that_comes_twice_runs_once() {
        let first = next("30 1 * * *", "2026-10-24T12:00:00+01:00[Europe/Lisbon]");
        assert_eq!(first, at("2026-10-25T01:30:00+01:00[Europe/Lisbon]"));
        let cron = Cron::parse("30 1 * * *").unwrap();
        assert_eq!(
            cron.next_after(&first),
            Some(at("2026-10-26T01:30:00+00:00[Europe/Lisbon]"))
        );
        let after_both = at("2026-10-25T05:00:00+00:00[Europe/Lisbon]");
        assert_eq!(cron.last_until(&after_both), Some(first));
    }
}
