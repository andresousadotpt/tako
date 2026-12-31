use std::time::Duration;

use jiff::civil::Date;
use tako_protocol::practice::{Format, PracticeItem};

pub const TITLE: &str = "Practice";
pub const ALL_REPOS: &str = "All repos";
pub const NO_REPO: &str = "No repo";
pub const SPACE_TO_FLIP: &str = "Space to flip";
pub const FORGOT: &str = "Forgot";
pub const WITH_EFFORT: &str = "Recalled with effort";
pub const EASILY: &str = "Recalled easily";
pub const SAVE_YOUR_ANSWER: &str = "save your answer";
pub const CHECK: &str = "Check";
pub const CHECKING: &str = "Checking…";
pub const RIGHT: &str = "Right.";
pub const ONE_GAP: &str = "Almost. One gap:";
pub const WRONG: &str = "Not yet.";
pub const COMPARE_IT_YOURSELF: &str = "No agent is ready. Compare it yourself:";
pub const THE_CODE_SAYS: &str = "The test can't run here. The code says:";
pub const YOUR_WAY_WORKS: &str = "Right. Your way works too.";
pub const STOP: &str = "Stop";
pub const THE_FIX: &str = "The fix:";
pub const IS_OVER: &str = "Done. It doesn't come back.";
pub const READ_THIS: &str = "Read this";
pub const TOO_HARD: &str = "Too hard";
pub const FLAG: &str = "⚑ Flag";
pub const WAITS_FOR_A_LEARNING_SESSION: &str = "It waits for a learning session.";
pub const IS_FLAGGED: &str = "Flagged. It's gone, and nothing counts.";
pub const UNDO: &str = "Undo";
pub const OPEN_THE_FILE: &str = "Open the file";
pub const THE_CODE_IS_GONE: &str = "The code is gone.";
pub const YOUR_WORDS: &str = "In one or two sentences";
pub const NOTHING_READY: &str = "Nothing ready.";
pub const NO_ITEM: &str = "No practice item this time";
pub const WHERE_ITEMS_COME_FROM: &str = "New items come from your guesses and gaps.";

pub const OPEN_THE_EDITOR: &str = "Open the editor";
pub const GO_ON: &str = "Go on";
pub const THE_CLOCK_STARTS_IN_THE_EDITOR: &str = "The clock starts in the editor";
pub const YOUR_CODE_IS_STILL_THERE: &str = "left. Your code is still there.";
pub const BACK: &str = "‹ Practice";
pub const BACK_TO_PRACTICE: &str = "Back to Practice";
pub const NO_AI_DRILL: &str = "NO-AI DRILL";
pub const LEFT_OF_5_MINUTES: &str = "left of 5 minutes";
pub const TIME_IS_UP: &str = "Time's up";
pub const YOUR_REPO_STAYS: &str = "Your repo stays as it is";
pub const NO_HELP: &str = "No arms, no hints, no autocomplete.";
pub const THE_CLOCK_GOES_ON: &str = "The clock goes on when you type.";
pub const SHOW_THE_CODE: &str = "Show the code";
pub const RUN_THE_TEST: &str = "Run the test  ⌘↵";
pub const CHECK_YOUR_CODE: &str = "Check  ⌘↵";
pub const THE_TEST_PASSED: &str = "The test passed.";
pub const YOU_LOOKED: &str = "You looked at the code.";
pub const REBUILD_IT_TOMORROW: &str =
    "Rebuild it tomorrow. That works better than reading it twice.";
pub const THE_TEST_CANT_RUN: &str = "The test can't run here. Compare it yourself:";
pub const WHAT_THE_CODE_SAYS: &str = "The code says";
pub const YOUR_CODE: &str = "Your code";

const DAYS_WITH_A_NAME: i32 = 7;

pub fn heading(item: &PracticeItem) -> &'static str {
    if item.has_changed {
        return "THIS CHANGED";
    }
    if item.error.is_some() {
        return "WHAT CAUSED IT";
    }
    match item.format {
        Format::Flashcard => "FLASHCARD",
        Format::Explain => "EXPLAIN BACK",
        Format::Trace => "TRACE",
        Format::OrderLines => "PUT THE LINES IN ORDER",
        Format::MultipleChoice => "MULTIPLE CHOICE",
        Format::Coding => "CODING EXERCISE",
        Format::BreakIt => "BREAK IT",
        Format::Drill => NO_AI_DRILL,
    }
}

pub fn what_changed_in(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    format!("What do you think changed in {name}, and why?")
}

pub fn the_fix_in(file: &str) -> String {
    format!("The fix, in {file}:")
}

pub fn enter_runs(command: &str) -> String {
    format!("↵ runs {command} in a copy of the repo.")
}

pub fn running(command: &str) -> String {
    format!("Running {command}")
}

pub fn the_code_says(says: &str) -> String {
    format!("The code says {says}.")
}

pub fn time_left(left: Duration) -> String {
    let seconds = left.as_secs() + u64::from(left.subsec_nanos() > 0);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub fn you_took(spent: Duration) -> String {
    let seconds = spent.as_secs();
    format!("You took {}:{:02}.", seconds / 60, seconds % 60)
}

pub fn take_the_time_you_need(day: Option<&str>, today: Date) -> String {
    match day.and_then(|day| in_days(day, today)) {
        Some(day) => format!("Take the time you need. A pass now comes back {day}."),
        None => "Take the time you need.".to_string(),
    }
}

pub fn title_and_ask(question: &str) -> (&str, &str) {
    question
        .split_once(". ")
        .unwrap_or((question.trim_end_matches('.'), ""))
}

pub fn cant_open_the_drill(error: &str) -> String {
    format!("tako can't open the drill: {error}")
}

pub fn ready(count: usize) -> String {
    format!("{count} ready")
}

pub fn nothing_ready(next: Option<&str>, today: Date) -> String {
    let next = next.and_then(|day| day.parse::<Date>().ok());
    match next.map(|day| next_item(day, today)) {
        Some(next) => format!("{NOTHING_READY} {next}"),
        None => NOTHING_READY.to_string(),
    }
}

fn next_item(day: Date, today: Date) -> String {
    match days_until(day, today) {
        ..=1 => "Next item tomorrow.".to_string(),
        days if days < DAYS_WITH_A_NAME => format!("Next item on {}.", day.strftime("%A")),
        _ => format!("Next item on {}.", day.strftime("%B %-d")),
    }
}

pub fn comes_back(day: &str, today: Date) -> Option<String> {
    Some(format!("Comes back {}", in_days(day, today)?))
}

pub fn in_days(day: &str, today: Date) -> Option<String> {
    Some(match days_until(day.parse().ok()?, today) {
        ..=0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        days => format!("in {days} days"),
    })
}

fn days_until(day: Date, today: Date) -> i32 {
    (day - today).get_days()
}

pub fn was_line(place: usize) -> String {
    format!("was line {}", place + 1)
}

pub fn minutes(minutes: u8) -> String {
    format!("{minutes} min")
}

pub fn commit(commit: &str) -> String {
    let short: String = commit.chars().take(7).collect();
    format!("commit {short}")
}

pub fn short_path(path: &str) -> String {
    let mut parts: Vec<&str> = path.rsplit('/').take(2).collect();
    parts.reverse();
    parts.join("/")
}

pub fn address(url: &str) -> String {
    let address = url.split_once("://").map_or(url, |(_, address)| address);
    address.trim_end_matches('/').to_string()
}

pub fn cant_read(file: &str, line: Option<u64>, message: &str) -> String {
    let at = line.map_or(String::new(), |line| format!("line {line}: "));
    format!("tako can't read {file}: {at}{message}")
}

pub fn cant_list(error: &str) -> String {
    format!("tako can't list your practice items: {error}")
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn the_next_item_has_a_day_you_can_picture() {
        let today = date(2026, 12, 28);
        let says = |day: &str| nothing_ready(Some(day), today);
        assert_eq!(says("2026-12-29"), "Nothing ready. Next item tomorrow.");
        assert_eq!(says("2027-01-01"), "Nothing ready. Next item on Friday.");
        assert_eq!(
            says("2027-01-11"),
            "Nothing ready. Next item on January 11."
        );
        assert_eq!(nothing_ready(None, today), "Nothing ready.");
    }

    #[test]
    fn the_clock_shows_the_second_that_runs() {
        let left = |millis| time_left(Duration::from_millis(millis));
        assert_eq!(left(300_000), "05:00");
        assert_eq!(left(251_200), "04:12");
        assert_eq!((left(400), left(0)), ("00:01".into(), "00:00".into()));
        assert_eq!(you_took(Duration::from_millis(200_900)), "You took 3:20.");
    }

    #[test]
    fn a_drill_has_a_title_and_what_it_asks() {
        let split = title_and_ask("Rebuild backoff(). It doubles the wait. Then it stops.");
        let ask = "It doubles the wait. Then it stops.";
        assert_eq!(split, ("Rebuild backoff()", ask));
        assert_eq!(title_and_ask("Rebuild it."), ("Rebuild it", ""));
    }

    #[test]
    fn a_path_keeps_its_last_folder() {
        assert_eq!(short_path("packages/sync/lib/net.ts"), "lib/net.ts");
        assert_eq!(short_path("net.ts"), "net.ts");
    }

    #[test]
    fn a_day_reads_as_a_wait() {
        let today = date(2026, 12, 28);
        let says = |day: &str| in_days(day, today).unwrap();
        assert_eq!(says("2026-12-28"), "today");
        assert_eq!(says("2026-12-29"), "tomorrow");
        assert_eq!(says("2027-01-11"), "in 14 days");
        assert_eq!(in_days("soon", today), None);
    }
}
