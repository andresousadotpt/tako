use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use time::OffsetDateTime;

const DAYS_BEFORE_TODAY: i64 = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Months {
    pub first_day: Date,
    pub now: OffsetDateTime,
    pub start: OffsetDateTime,
    pub a_week_ago: OffsetDateTime,
    start_of_the_last: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Month {
    This,
    Last,
}

impl Months {
    pub fn at(now: Timestamp, zone: &TimeZone) -> Result<Months, jiff::Error> {
        let today = zone.to_datetime(now).date();
        let first_day = today.first_of_month();
        let start = |day: Date| {
            let start = day.to_zoned_datetime(zone.clone())?;
            moment(start.timestamp())
        };
        Ok(Months {
            first_day,
            now: moment(now)?,
            start: start(first_day)?,
            a_week_ago: start(today.checked_sub(DAYS_BEFORE_TODAY.days())?)?,
            start_of_the_last: start(first_day.checked_sub(1.month())?)?,
        })
    }

    pub fn of(&self, at: OffsetDateTime) -> Option<Month> {
        if at >= self.start {
            Some(Month::This)
        } else if at >= self.start_of_the_last {
            Some(Month::Last)
        } else {
            None
        }
    }

    pub fn has(&self, at: Timestamp) -> bool {
        moment(at).is_ok_and(|at| self.of(at) == Some(Month::This))
    }
}

fn moment(at: Timestamp) -> Result<OffsetDateTime, jiff::Error> {
    OffsetDateTime::from_unix_timestamp_nanos(at.as_nanosecond())
        .map_err(|error| jiff::Error::from_args(format_args!("{error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn month_of(now: &str, zone: &str, at: &str) -> Option<Month> {
        let zone = TimeZone::get(zone).unwrap();
        let months = Months::at(now.parse().unwrap(), &zone).unwrap();
        months.of(moment(at.parse().unwrap()).unwrap())
    }

    #[test]
    fn a_month_starts_at_midnight_where_you_are() {
        let now = "2026-12-15T12:00:00Z";
        for (zone, starts) in [
            ("UTC", "2026-12-01T00:00:00Z"),
            ("Asia/Tokyo", "2026-11-30T15:00:00Z"),
            ("America/New_York", "2026-12-01T05:00:00Z"),
        ] {
            let start: Timestamp = starts.parse().unwrap();
            let before = (start - 1.second()).to_string();
            assert_eq!(month_of(now, zone, starts), Some(Month::This), "{zone}");
            assert_eq!(month_of(now, zone, &before), Some(Month::Last), "{zone}");
        }
    }

    #[test]
    fn in_january_the_last_month_is_december() {
        let now = "2027-01-01T09:00:00Z";
        let of = |at| month_of(now, "UTC", at);
        assert_eq!(of("2026-12-31T23:59:59Z"), Some(Month::Last));
        assert_eq!(of("2026-12-01T00:00:00Z"), Some(Month::Last));
        assert_eq!(of("2026-11-30T23:59:59Z"), None);
    }
}
