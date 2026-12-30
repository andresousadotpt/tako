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
        Format::Drill => "NO-AI DRILL",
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
