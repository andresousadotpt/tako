const DAYS: [&str; 7] = [
    "Sundays",
    "Mondays",
    "Tuesdays",
    "Wednesdays",
    "Thursdays",
    "Fridays",
    "Saturdays",
];
const DAY_NAMES: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const ANY: &str = "*";

pub fn of(line: &str) -> Option<String> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    let &[minute, hour, day, month, weekday] = parts.as_slice() else {
        return None;
    };
    if month != ANY {
        return None;
    }
    let every_day = weekday == ANY;
    if day != ANY {
        let day = every_day.then(|| day_of_the_month(day))??;
        let time = time_of_day(minute, hour)?;
        return Some(format!("the {day} of each month at {time}"));
    }
    match (minute, hour) {
        (ANY, ANY) if every_day => Some("every minute".to_string()),
        (_, ANY) if every_day => every(minute, "minute").or_else(|| at_a_minute(minute)),
        ("0", _) if every_day && hour.contains('/') => every(hour, "hour"),
        _ => {
            let time = time_of_day(minute, hour)?;
            Some(format!("{} at {time}", days(weekday)?))
        }
    }
}

pub fn lowercase_start(text: &str) -> String {
    let text = text.trim_end_matches('.');
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_lowercase().chain(letters).collect(),
        None => String::new(),
    }
}

fn every(part: &str, unit: &str) -> Option<String> {
    let count: u32 = part.strip_prefix("*/")?.parse().ok()?;
    let divides_evenly = (if unit == "hour" { 24 } else { 60 }) % count.max(1) == 0;
    match count {
        1 => Some(format!("every {unit}")),
        _ if divides_evenly => Some(format!("every {count} {unit}s")),
        _ => None,
    }
}

fn at_a_minute(minute: &str) -> Option<String> {
    match minute.parse::<u32>().ok()? {
        0 => Some("every hour".to_string()),
        1 => Some("every hour, 1 minute past".to_string()),
        minute => Some(format!("every hour, {minute} minutes past")),
    }
}

fn time_of_day(minute: &str, hour: &str) -> Option<String> {
    let (minute, hour): (u32, u32) = (minute.parse().ok()?, hour.parse().ok()?);
    Some(format!("{hour:02}:{minute:02}"))
}

fn day_of_the_month(day: &str) -> Option<String> {
    let day: u32 = day.parse().ok()?;
    let ending = match (day % 10, day) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    Some(format!("{day}{ending}"))
}

fn days(weekday: &str) -> Option<String> {
    if weekday == ANY {
        return Some("every day".to_string());
    }
    let mut named = [false; DAYS.len()];
    for part in weekday.split(',') {
        let (first, last) = match part.split_once('-') {
            Some((first, last)) => (day_number(first)?, day_number(last)?),
            None => (day_number(part)?, day_number(part)?),
        };
        for day in first..=last {
            named[day % DAYS.len()] = true;
        }
    }
    Some(match named {
        [false, true, true, true, true, true, false] => "weekdays".to_string(),
        [true, false, false, false, false, false, true] => "weekends".to_string(),
        [true, true, true, true, true, true, true] => "every day".to_string(),
        _ => list(&monday_first(&named)),
    })
}

fn monday_first(named: &[bool; DAYS.len()]) -> Vec<&'static str> {
    (1..=DAYS.len())
        .map(|day| day % DAYS.len())
        .filter(|day| named[*day])
        .map(|day| DAYS[day])
        .collect()
}

fn day_number(text: &str) -> Option<usize> {
    let named = DAY_NAMES
        .iter()
        .position(|name| name.eq_ignore_ascii_case(text));
    named.or_else(|| text.parse().ok().filter(|day| *day <= DAYS.len()))
}

fn list(days: &[&str]) -> String {
    match days {
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] if !rest.is_empty() => format!("{}, and {last}", rest.join(", ")),
        _ => days.concat(),
    }
}

#[cfg(test)]
mod tests {
    use crate::cron::Cron;

    fn words(line: &str) -> String {
        Cron::parse(line).unwrap().words()
    }

    #[test]
    fn says_the_common_lines_in_plain_words() {
        for (line, said) in [
            ("0 3 * * *", "every day at 03:00"),
            ("0 9 * * 1", "Mondays at 09:00"),
            ("0 9 * * mon", "Mondays at 09:00"),
            ("0 9 * * 7", "Sundays at 09:00"),
            ("15 9 * * 1,4", "Mondays and Thursdays at 09:15"),
            ("0 9 * * 0,1,3", "Mondays, Wednesdays, and Sundays at 09:00"),
            ("0 9 * * 1-5", "weekdays at 09:00"),
            ("0 9 * * 6-7", "weekends at 09:00"),
            ("0 */6 * * *", "every 6 hours"),
            ("0 */1 * * *", "every hour"),
            ("0 * * * *", "every hour"),
            ("30 * * * *", "every hour, 30 minutes past"),
            ("*/15 * * * *", "every 15 minutes"),
            ("* * * * *", "every minute"),
            ("0 9 1 * *", "the 1st of each month at 09:00"),
            ("30 8 22 * *", "the 22nd of each month at 08:30"),
            ("0 9 11 * *", "the 11th of each month at 09:00"),
        ] {
            assert_eq!(words(line), said, "{line}");
        }
    }

    #[test]
    fn any_other_line_gets_a_sentence_from_croner() {
        for (line, said) in [
            ("0 9 * 6 1", "at 09:00, on Monday, in June"),
            ("0 9 * * 1#1", "at 09:00, on the 1st Monday of the month"),
            ("0 */7 * * *", "at minute 0, of hour 0, 7, 14, and 21"),
        ] {
            assert_eq!(words(line), said, "{line}");
        }
    }
}
