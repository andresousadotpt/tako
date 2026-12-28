use jiff::civil::Date;
use tako_protocol::task::{Compare, CompareOutcome, Confidence};
use tako_terminal::visible;

use crate::pins::PinMark;

pub const SIDE_BY_SIDE: &str = "Space  side by side";
pub const WHY_IT_MATTERS: &str = "Why it matters";
pub const YOUR_GUESS: &str = "Your guess";
pub const NO_IDEA: &str = "“I don't know”";
pub const GOT_IT: &str = "Got it";
pub const LINE_GONE: &str = "  ·  line gone";
pub const LINE_GONE_MEANS: &str = "This line isn't in the diff anymore.";
pub const CLOSE_THE_COMPARE: &str = "close the compare";

pub fn outcome(compare: &Compare) -> String {
    let surprises = match compare.surprises() {
        1 => "1 surprise".to_string(),
        count => format!("{count} surprises"),
    };
    match compare.outcome() {
        CompareOutcome::Right => "Right".to_string(),
        CompareOutcome::Close if compare.surprises() == 0 => "Close".to_string(),
        CompareOutcome::Close => format!("Close · {surprises}"),
        CompareOutcome::Surprise => surprises,
        CompareOutcome::Gap => "Gap".to_string(),
        CompareOutcome::NotChecked => "Not checked".to_string(),
    }
}

pub fn nobody_checked(compare: &Compare) -> String {
    if !compare.guess.is_empty() {
        return "The Coach couldn't check your guess. It counts for nothing.".to_string();
    }
    let result = match compare.was_found {
        true => format!("This is what the {} found.", visible(&compare.by.name)),
        false => "These files changed.".to_string(),
    };
    format!("The Coach couldn't say why. {result}")
}

pub fn how_sure(compare: &Compare) -> Option<&'static str> {
    if compare.outcome() == CompareOutcome::Gap {
        return Some("No guess");
    }
    compare.confidence.map(|confidence| match confidence {
        Confidence::Guessing => "You were guessing",
        Confidence::FairlySure => "You were fairly sure",
        Confidence::Certain => "You were certain",
    })
}

pub fn pin(mark: PinMark) -> &'static str {
    match mark {
        PinMark::RightGuess => "Your guess ✓",
        PinMark::WrongGuess => YOUR_GUESS,
        PinMark::Surprise => "Surprise",
    }
}

pub fn what_the_arm_did(compare: &Compare) -> String {
    let did = if compare.was_found { "found" } else { "did" };
    format!("What the {} {did}", visible(&compare.by.name))
}

pub fn show_more(hidden: usize) -> String {
    format!("Show {hidden} more")
}

pub fn ask_the_arm(name: &str) -> String {
    format!("ask the {name}")
}

pub fn saved_for_practice(due: &str, today: Date) -> Option<String> {
    let due: Date = due.parse().ok()?;
    let when = match (due - today).get_days() {
        ..=0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        days => format!("in {days} days"),
    };
    Some(format!("✦ Saved for practice {when}"))
}

#[cfg(test)]
mod tests {
    use tako_testkit::sample_task;

    use super::*;

    fn sample() -> Compare {
        sample_task("compare-open").compares.remove(0)
    }

    #[test]
    fn the_tag_counts_the_surprises() {
        let mut compare = sample();
        assert_eq!(outcome(&compare), "Close · 1 surprise");
        compare.result[0].surprise = true;
        assert_eq!(outcome(&compare), "Close · 2 surprises");
        compare.guess[0].right = false;
        assert_eq!(outcome(&compare), "2 surprises");
        compare.guess.clear();
        assert_eq!(outcome(&compare), "Gap");
    }

    #[test]
    fn a_guess_with_no_surprise_is_right_or_close() {
        let mut compare = sample();
        compare.result[1].surprise = false;
        assert_eq!(outcome(&compare), "Right");
        let mut wrong = compare.guess[0].clone();
        wrong.right = false;
        compare.guess.push(wrong);
        assert_eq!(outcome(&compare), "Close");
    }

    #[test]
    fn the_head_says_how_sure_you_were() {
        let mut compare = sample();
        assert_eq!(how_sure(&compare), Some("You were fairly sure"));
        compare.confidence = Some(Confidence::Certain);
        assert_eq!(how_sure(&compare), Some("You were certain"));
        compare.confidence = None;
        assert_eq!(how_sure(&compare), None);
        compare.guess.clear();
        assert_eq!(how_sure(&compare), Some("No guess"));
    }

    #[test]
    fn an_arm_that_changed_nothing_found_the_result() {
        let mut compare = sample();
        assert_eq!(what_the_arm_did(&compare), "What the Writer did");
        compare.was_found = true;
        compare.by.name = "Tester".to_string();
        assert_eq!(what_the_arm_did(&compare), "What the Tester found");
    }

    #[test]
    fn practice_comes_back_on_a_day_of_your_calendar() {
        let today: Date = "2026-12-30".parse().unwrap();
        let shown = |due: &str| saved_for_practice(due, today);
        let says = |when: &str| Some(format!("✦ Saved for practice {when}"));
        assert_eq!(shown("2026-12-29"), says("today"));
        assert_eq!(shown("2026-12-30"), says("today"));
        assert_eq!(shown("2026-12-31"), says("tomorrow"));
        assert_eq!(shown("2027-01-01"), says("in 2 days"));
        assert_eq!(shown("2027-02-15"), says("in 47 days"));
        assert_eq!(shown("soon"), None);
    }
}
