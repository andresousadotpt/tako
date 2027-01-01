use jiff::civil::Date;
use tako_protocol::learner::{HowSkipped, Question, Share};
use tako_protocol::progress::{MostAnswers, Pet};

pub const TITLE: &str = "Progress";
pub const SHIPPED: &str = "SHIPPED";
pub const PREDICTIONS_RIGHT: &str = "PREDICTIONS RIGHT";
pub const CONCEPTS_PROVEN: &str = "CONCEPTS PROVEN";
pub const PRACTICE: &str = "PRACTICE";
pub const LEARNING_TOOK: &str = "LEARNING TOOK";
pub const NO_PERCENT: &str = "–";
pub const LEDGER: &str = "Ledger";
pub const START: &str = "Start";
pub const NOTHING_WAITS: &str = "Nothing waits for you.";
pub const WHAT_GOES_HERE: &str = "Code you never read and questions you skip go here.";
pub const AT_MOST_ONCE: &str = "tako reminds you of this at most once per session.";
pub const CLEARED: &str = "Cleared";
pub const YOU_READ_IT: &str = "You read it.";
pub const YOU_EXPLAINED_IT: &str = "You explained it.";
pub const SHIPPED_WITH_LEARNING_OFF: &str = "Shipped with learning off.";
pub const THE_CODE_IS_GONE: &str = "The code is gone.";
pub const WAITS_FOR_A_LEARNING_SESSION: &str = "It waits for a learning session.";
pub const GONE_AND_WAITS: &str = "The code is gone. It waits for a learning session.";
pub const CANT_COUNT: &str = "tako can't count this month";
pub const CANT_READ_THE_LEDGER: &str = "tako can't read your ledger";
pub const TRY_AGAIN: &str = "Try again";
pub const MOST_TENTACLES: usize = 8;

const FEWEST_GUESSES: u32 = 5;
const THIS_MONTH: &str = "this month";
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;

fn counted(count: u32, one: &str, many: &str) -> String {
    let noun = if count == 1 { one } else { many };
    format!("{count} {noun}")
}

fn month(day: Date) -> String {
    day.strftime("%B").to_string()
}

pub fn so_far(first_day: Date) -> String {
    format!("{} so far · all repos", month(first_day))
}

pub fn you_have_debt(items: u32) -> String {
    let items = counted(items, "item", "items");
    format!("You have {items} of learning debt. Clear one in 5 minutes?")
}

pub fn pull_requests(count: u32) -> String {
    counted(count, "PR", "PRs")
}

pub fn merged_in(repos: u32) -> String {
    match repos {
        0 => format!("merged {THIS_MONTH}"),
        repos => format!("merged in {}", counted(repos, "repo", "repos")),
    }
}

pub fn percent(share: Share) -> String {
    match share.percent {
        Some(percent) => format!("{percent}%"),
        None => NO_PERCENT.to_string(),
    }
}

pub fn against_last_month(this_month: Share, last_month: Share, first_day: Date) -> String {
    let Some(now) = this_month.percent else {
        let made = this_month.answers;
        return format!("after {FEWEST_GUESSES} guesses. You made {made}");
    };
    let last = month(first_day.yesterday().unwrap_or(first_day));
    match last_month.percent {
        None => format!("fewer than {FEWEST_GUESSES} in {last}"),
        Some(before) if before == now => format!("the same as in {last}"),
        Some(before) if before < now => format!("up from {before}% in {last}"),
        Some(before) => format!("down from {before}% in {last}"),
    }
}

pub fn new_concepts(proven: u32, new: u32) -> String {
    match (proven, new) {
        (0, _) => "practice moves them".to_string(),
        (_, 0) => format!("none new {THIS_MONTH}"),
        (_, new) => format!("{new} new {THIS_MONTH}"),
    }
}

pub fn items(count: u32) -> String {
    counted(count, "item", "items")
}

pub fn most(most: Option<MostAnswers>) -> &'static str {
    match most {
        Some(MostAnswers::WhileArmsWorked) => "most while arms worked",
        Some(MostAnswers::WithNoArmWorking) => "most with no arm working",
        None => THIS_MONTH,
    }
}

pub fn time(seconds: u64) -> String {
    let minutes = seconds.div_ceil(MINUTE);
    let hours = minutes * MINUTE / HOUR;
    let rest = minutes % (HOUR / MINUTE);
    match (hours, rest) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

pub fn in_tasks_and_practice(seconds_in_practice: u64) -> String {
    match seconds_in_practice {
        0 => "in tasks".to_string(),
        seconds => format!("in tasks. Practice: {}", time(seconds)),
    }
}

pub fn black_boxes_and_skipped(black_boxes: usize, skipped: usize) -> String {
    let boxes = if black_boxes == 1 {
        "black box"
    } else {
        "black boxes"
    };
    let counts = [(black_boxes, boxes), (skipped, "skipped")];
    let counts = counts.into_iter().filter(|(count, _)| *count > 0);
    let counts: Vec<String> = counts.map(|(count, of)| format!("{count} {of}")).collect();
    counts.join(" · ")
}

pub fn clear_one(oldest: &str) -> String {
    format!("Clear one in 5 minutes? {oldest} is the oldest.")
}

pub fn show_all(items: usize) -> String {
    format!("Show all {items}")
}

pub fn arms_changed_it(times: u32) -> String {
    let times = match times {
        1 => "once".to_string(),
        times => format!("{times} times"),
    };
    format!("Arms changed it {times}. You never read it.")
}

fn named(question: Question) -> (&'static str, &'static str) {
    match question {
        Question::Guess => ("guess", "guesses"),
        Question::Hypothesis => ("hypothesis", "hypotheses"),
        Question::Pretest => ("pretest answer", "pretest answers"),
        Question::Trace => ("hop", "hops"),
        Question::ExplainBack => ("explain-back", "explain-backs"),
        Question::Blank => ("blank", "blanks"),
        Question::Practice | Question::FlashRound => ("practice item", "practice items"),
        Question::Review => ("review", "reviews"),
    }
}

pub fn skipped(question: Question, count: usize, file: Option<&str>, repo: Option<&str>) -> String {
    let (one, many) = named(question);
    let place = match (count, file, repo) {
        (1, Some(file), _) => format!(" on {file}"),
        (_, _, Some(repo)) => format!(" in {repo}"),
        _ => String::new(),
    };
    match count {
        1 => format!("Skipped: {one}{place}"),
        count => format!("Skipped: {count} {many}{place}"),
    }
}

pub fn how_you_skipped(how: Option<HowSkipped>, count: usize) -> String {
    let is_one = count == 1;
    let it = if is_one { "it" } else { "them" };
    let waits = if is_one {
        "It waits here."
    } else {
        "They wait here."
    };
    let on = match count {
        1 => String::new(),
        2 => " on both".to_string(),
        count => format!(" on all {count}"),
    };
    match how {
        Some(HowSkipped::Skipped) => format!("You pressed Skip{on}. {waits}"),
        Some(HowSkipped::Peeked) => "You peeked at the diff first.".to_string(),
        Some(HowSkipped::HandedBack) => format!("You handed {it} back. {waits}"),
        Some(HowSkipped::LearningOff) => "You turned learning off.".to_string(),
        Some(HowSkipped::NotChecked) => format!("Nobody could check {it}. {waits}"),
        None => waits.to_string(),
    }
}

pub fn age(since: Date, today: Date) -> String {
    match (today - since).get_days() {
        ..=0 => "today".to_string(),
        1 => "1 day".to_string(),
        days => format!("{days} days"),
    }
}

pub fn has_tentacles(grown: usize) -> String {
    match grown {
        0 => "Your tako has no tentacles yet".to_string(),
        MOST_TENTACLES => format!("Your tako has all {MOST_TENTACLES} tentacles"),
        grown => format!("Your tako has {grown} of {MOST_TENTACLES} tentacles"),
    }
}

pub fn how_it_grows(pet: &Pet) -> String {
    let pale = pet.tentacles.iter().filter(|one| one.check_is_due).count();
    let grown = pet.tentacles.len();
    let mastered = pet.mastered as usize;
    match (grown, pale) {
        (0, _) => "It grows one for each concept you master: right, on different days.".to_string(),
        (_, 0) if mastered > grown => {
            format!("You master {mastered} concepts. Here are the newest {grown}.")
        }
        (_, 0) => "It grows one for each concept you master.".to_string(),
        (_, 1) => "1 is pale: answer about it once, and it gets its color back.".to_string(),
        (_, pale) => {
            format!("{pale} are pale: answer about them once, and they get their color back.")
        }
    }
}

pub fn and_more(count: usize) -> String {
    format!("and {count} more")
}

pub fn levels_to_go(concept: &str, levels: u8) -> String {
    let levels = counted(u32::from(levels), "level", "levels");
    format!("{concept}: {levels} to go")
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use tako_protocol::progress::Tentacle;

    use super::*;

    const DECEMBER: Date = date(2026, 12, 1);

    fn share(answers: u32, percent: Option<u8>) -> Share {
        Share { answers, percent }
    }

    #[test]
    fn the_reminder_counts_your_learning_debt() {
        let says = "You have 1 item of learning debt. Clear one in 5 minutes?";
        assert_eq!(you_have_debt(1), says);
        let says = "You have 3 items of learning debt. Clear one in 5 minutes?";
        assert_eq!(you_have_debt(3), says);
    }

    #[test]
    fn predictions_compare_with_the_last_month() {
        let now = share(20, Some(62));
        let says = |last| against_last_month(now, last, DECEMBER);
        assert_eq!(says(share(9, Some(48))), "up from 48% in November");
        assert_eq!(says(share(9, Some(70))), "down from 70% in November");
        assert_eq!(says(share(9, Some(62))), "the same as in November");
        assert_eq!(says(share(3, None)), "fewer than 5 in November");
        let few = against_last_month(share(2, None), share(9, Some(48)), DECEMBER);
        assert_eq!(few, "after 5 guesses. You made 2");
        let january = against_last_month(now, share(9, Some(48)), date(2027, 1, 1));
        assert_eq!(january, "up from 48% in December");
    }

    #[test]
    fn a_time_is_in_hours_and_minutes() {
        let shown = [0, 1, 59, 60, 61, 3_600, 6_000, 7_801].map(time);
        let expected = [
            "0 min",
            "1 min",
            "1 min",
            "1 min",
            "2 min",
            "1 h",
            "1 h 40 min",
            "2 h 11 min",
        ];
        assert_eq!(shown, expected);
    }

    #[test]
    fn a_skip_names_its_file_and_several_name_their_repo() {
        let guess = skipped(Question::Guess, 1, Some("cache.ts"), Some("web"));
        assert_eq!(guess, "Skipped: guess on cache.ts");
        let both = skipped(Question::ExplainBack, 2, Some("cache.ts"), Some("web"));
        assert_eq!(both, "Skipped: 2 explain-backs in web");
        let no_file = skipped(Question::Guess, 1, None, Some("web"));
        assert_eq!(no_file, "Skipped: guess in web");
        let nowhere = skipped(Question::Guess, 1, None, None);
        assert_eq!(nowhere, "Skipped: guess");
    }

    #[test]
    fn it_says_how_you_skipped_when_it_knows() {
        let pressed = Some(HowSkipped::Skipped);
        let says = [1, 2, 3].map(|count| how_you_skipped(pressed, count));
        assert_eq!(says[0], "You pressed Skip. It waits here.");
        assert_eq!(says[1], "You pressed Skip on both. They wait here.");
        assert_eq!(says[2], "You pressed Skip on all 3. They wait here.");
        assert_eq!(how_you_skipped(None, 1), "It waits here.");
    }

    #[test]
    fn the_pet_says_what_it_needs() {
        let pet = |grown: usize, pale: usize, mastered: u32| Pet {
            mastered,
            tentacles: (0..grown)
                .map(|at| Tentacle {
                    concept: at.to_string(),
                    check_is_due: at < pale,
                })
                .collect(),
            next: None,
        };
        let newest = how_it_grows(&pet(8, 0, 12));
        assert_eq!(newest, "You master 12 concepts. Here are the newest 8.");
        assert!(how_it_grows(&pet(5, 1, 5)).starts_with("1 is pale"));
        assert!(how_it_grows(&pet(8, 2, 12)).starts_with("2 are pale"));
        assert_eq!(has_tentacles(8), "Your tako has all 8 tentacles");
        assert_eq!(has_tentacles(1), "Your tako has 1 of 8 tentacles");
    }

    #[test]
    fn the_ledger_counts_what_is_in_it() {
        assert_eq!(black_boxes_and_skipped(2, 3), "2 black boxes · 3 skipped");
        assert_eq!(black_boxes_and_skipped(1, 0), "1 black box");
        assert_eq!(black_boxes_and_skipped(0, 0), "");
    }

    #[test]
    fn an_age_counts_your_days() {
        let since = |day| age(day, date(2026, 12, 31));
        assert_eq!(since(date(2026, 12, 31)), "today");
        assert_eq!(since(date(2026, 12, 30)), "1 day");
        assert_eq!(since(date(2026, 12, 13)), "18 days");
    }
}
