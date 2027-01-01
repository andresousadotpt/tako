use std::path::Path;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use tako_protocol::learner::{Ability, Question, Share};
use tako_protocol::learning_session::{
    ClearedSkip, Ended, Form, PretestAnswer, Suggestion, Topic, WhySuggested, YouSaid,
};
use tako_terminal::visible;

use super::{brain_map, progress};

pub const THE_PICK: &str = "/learning";
pub const WHAT_TO_LEARN: &str = "What do you want to learn?";
pub const ONE_IDEA: &str = "One idea at a time. You do part of it yourself.";
pub const OR_NAME_A_TOPIC: &str = "Or name a topic, a file, or a folder";
pub const NAME_A_TOPIC: &str = "Name a topic, a file, or a folder";
pub const TIME: &str = "Time";
pub const START: &str = "Start";
pub const STARTING: &str = "Starting…";
pub const DISMISS: &str = "Dismiss";
pub const WITH_NO_REPO: &str =
    "With no repo, the code goes in a scratch folder. Nothing lands in your repos.";
pub const PICK_ANOTHER: &str = "Pick another";

pub const STEPS: [&str; 6] = ["Pick", "Pretest", "Do it", "Explain", "Review", "Close"];
pub const TIMES_UP: &str = "Time's up";
pub const NO_TIME_LIMIT: &str = "No time limit";
pub const FINISH_THIS_PART: &str = "Finish this part. Then one last question, and you are done.";
pub const KEEP_GOING: &str = "Keep going";

pub const BEFORE_YOU_LEARN: &str = "Before you learn";
pub const ESC: &str = "Esc";
pub const SKIP: &str = "Skip";
pub const SKIP_THE_REST: &str = "Skip the rest";
pub const DONT_KNOW: &str = "Don't know";
pub const HOW_SURE: &str = "How sure?";
pub const WRONG_GUESSES_HELP: &str = "Wrong guesses help too: you remember the answer better.";
pub const NO_QUESTIONS_FIRST: &str = "The Coach isn't ready, so no questions first.";
pub const GO_ON: &str = "Go on";

pub const PLAN: &str = "Plan";
pub const GO: &str = "Go";
pub const IN_A_SCRATCH_FOLDER: &str = "In a scratch folder. It goes when you delete the session.";
pub const IN_NEW_FILES: &str = "In new files in your folder.";

pub const YOURS: &str = "Yours";
pub const THE_WRITERS: &str = "The Writer's";
pub const COACH: &str = "Coach";
pub const CHANGE_IT: &str = "Change it";
pub const CHANGE_MINE: &str = "Change mine";
pub const NO_PART_FOR_YOU: &str = "The Writer left no part for you this time.";
pub const NOT_CHECKED: &str = "Not checked: the Coach isn't ready. Nothing counts.";
pub const TRY_AGAIN: &str = "Try again";

pub const DUE_ITEM: &str = "Due item";
pub const TOO_HARD_BEFORE: &str = "You marked this one Too hard. You know more now: try it?";
pub const NOT_YET: &str = "Not yet";
pub const TRY_IT: &str = "Try it";
pub const NEXT: &str = "Next";

pub const WHATS_UNCLEAR: &str = "What's still unclear?";
pub const NEW_SESSION: &str = "New session";

pub const GUESS_FIRST: &str = "Guess first";
pub const ONE_PART_IS_YOURS: &str = "1 part is yours";
pub const UNCLEAR: &str = "What's unclear?";
pub const DUE_ITEMS: &str = "Due items";

const MINUTE: u32 = 60;
const A_WEEK: i32 = 7;

pub fn minutes(minutes: u32) -> String {
    format!("{minutes} min")
}

pub fn min_left(seconds: u32) -> String {
    format!("{} min left", seconds.div_ceil(MINUTE))
}

pub fn paused(seconds: u32) -> String {
    format!("Paused · {}", min_left(seconds))
}

pub fn step_of_all(place: usize) -> String {
    format!("{} of {}", place + 1, STEPS.len())
}

pub fn title(row: &Suggestion) -> String {
    let named = match &row.why {
        WhySuggested::Skipped { question, .. } => {
            let file = row.topic.files.first().map(|file| file_name(file));
            let about = file.or_else(|| row.topic.concepts.first().cloned());
            progress::skipped(*question, 1, about.as_deref(), None)
        }
        WhySuggested::WeakestAbility { ability, .. } => in_words(*ability).to_string(),
        _ => row.topic.name.clone(),
    };
    visible(&named)
}

pub fn why(row: &Suggestion, now: Timestamp, zone: &TimeZone) -> String {
    let day = |at: &str| at.parse().ok().map(|at| OnADay::of(at, now, zone));
    match &row.why {
        WhySuggested::StillUnclear { at, .. } => match day(at) {
            Some(day) => format!("Your last line. You wrote it {}.", day.in_a_sentence()),
            None => "Your last line.".to_string(),
        },
        WhySuggested::JustShipped { at } => match day(at) {
            Some(day) => format!("You shipped it {}.", day.in_a_sentence()),
            None => "You shipped it.".to_string(),
        },
        WhySuggested::Skipped { at, .. } => match day(at) {
            Some(day) => format!("Your oldest skip, from {}.", day.counted()),
            None => "Your oldest skip.".to_string(),
        },
        WhySuggested::BlackBox { times } => progress::arms_changed_it(*times),
        WhySuggested::TooHard { items } => {
            format!("You marked {} Too hard.", practice_items(*items))
        }
        WhySuggested::Stale { items: 1 } => "1 practice item has gone stale.".to_string(),
        WhySuggested::Stale { items } => {
            format!("{} have gone stale.", practice_items(*items))
        }
        WhySuggested::WeakestAbility { right, .. } => {
            format!(
                "{} in {}.",
                how_often_right(*right),
                visible(&row.topic.name)
            )
        }
    }
}

struct OnADay {
    date: Date,
    days_ago: i32,
}

impl OnADay {
    fn of(at: Timestamp, now: Timestamp, zone: &TimeZone) -> OnADay {
        let day = |time: Timestamp| time.to_zoned_datetime(zone.clone()).date();
        OnADay {
            date: day(at),
            days_ago: (day(now) - day(at)).get_days(),
        }
    }

    fn in_a_sentence(&self) -> String {
        match self.days_ago {
            ..=0 => "today".to_string(),
            1 => "yesterday".to_string(),
            days if days < A_WEEK => format!("on {}", self.date.strftime("%A")),
            days => format!("{days} days ago"),
        }
    }

    fn counted(&self) -> String {
        match self.days_ago {
            ..=0 => "today".to_string(),
            1 => "yesterday".to_string(),
            days => format!("{days} days ago"),
        }
    }
}

fn in_words(ability: Ability) -> &'static str {
    match ability {
        Ability::Understanding => "Understanding how it works",
        Ability::Reading => "Reading code",
        Ability::Debugging => "Finding the cause of a problem",
    }
}

fn how_often_right(right: Share) -> String {
    let percent = u32::from(right.percent.unwrap_or_default());
    let times = (right.answers * percent + 50) / 100;
    format!("Right {times} of {} times", right.answers)
}

fn practice_items(count: u32) -> String {
    match count {
        1 => "1 practice item".to_string(),
        count => format!("{count} practice items"),
    }
}

fn file_name(path: &str) -> String {
    let name = Path::new(path).file_name();
    name.map_or_else(
        || path.to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

pub fn finds_one_idea(arm: &str) -> String {
    format!("{} finds one idea and its sources", visible(arm))
}

pub fn what_it_read(topic: &Topic, files: usize, pages: usize) -> String {
    let counted = [(files, "file", "files"), (pages, "page", "pages")]
        .into_iter()
        .filter(|(count, _, _)| *count > 0)
        .map(|(count, one, many)| format!("{count} {}", if count == 1 { one } else { many }));
    let counted: Vec<String> = counted.collect();
    let name = visible(&topic.name);
    if counted.is_empty() {
        name
    } else {
        format!("{name} · {}", counted.join(", "))
    }
}

pub fn question_of(question: usize, of: usize) -> String {
    format!("{BEFORE_YOU_LEARN} · {} of {of}", question + 1)
}

pub fn pretest_answer(place: usize, answer: &PretestAnswer) -> String {
    let says = visible(&answer.answer);
    match answer.you {
        YouSaid::DontKnow => format!("{}. You didn't know: {says}", place + 1),
        YouSaid::Right | YouSaid::Wrong => format!("{}. {says}", place + 1),
    }
}

pub fn look_for(what: &str) -> String {
    format!("Look for this next: {}", visible(what))
}

pub fn why_this_form(form: Form) -> &'static str {
    match form {
        Form::ExampleFirst => "An example first, as this is new to you",
        Form::TryFirst => "You try first, as you know a part of it",
        Form::WriteItAll => "You write it all, as you know it",
    }
}

pub fn steps_of(form: Form) -> [&'static str; 2] {
    match form {
        Form::ExampleFirst => [
            "Writer shows one example, step by step",
            "You write a similar one",
        ],
        Form::TryFirst => [
            "You write a part from a short description",
            "Then you see the Writer's version next to yours",
        ],
        Form::WriteItAll => ["You write the whole part", "Then the Coach reviews it"],
    }
}

pub fn in_a_copy_of(repo: &str) -> String {
    format!("In a copy of {repo}. Your branch stays as it is.")
}

pub fn off_your_ledger(cleared: &[ClearedSkip]) -> Option<String> {
    let skips: Vec<String> = cleared.iter().map(one_skip).collect();
    (!skips.is_empty()).then(|| format!("Off your ledger: {}.", skips.join(", ")))
}

fn one_skip(skip: &ClearedSkip) -> String {
    let what = match skip.question {
        Question::Guess => "guess",
        Question::Hypothesis => "hypothesis",
        Question::Pretest => "pretest answer",
        Question::Trace => "hop",
        Question::ExplainBack => "explain-back",
        Question::Blank => "blank",
        Question::Practice | Question::FlashRound => "practice item",
        Question::Review => "review",
    };
    match &skip.about {
        Some(about) => format!("1 skipped {what} on {}", visible(&file_name(about))),
        None => format!("1 skipped {what}"),
    }
}

pub fn back_in_practice(comes_back: Option<&str>, today: Date) -> String {
    match comes_back.and_then(|day| super::practice::in_days(day, today)) {
        Some(day) => format!("Right. It is back in Practice, and comes again {day}."),
        None => "Right. It is back in Practice.".to_string(),
    }
}

pub fn done_in(seconds: u32) -> String {
    match seconds.div_ceil(MINUTE).max(1) {
        1 => "Done in 1 minute.".to_string(),
        minutes => format!("Done in {minutes} minutes."),
    }
}

pub fn how_it_moved(topic: &Topic, ended: &Ended) -> String {
    let name = visible(&topic.name);
    let level = brain_map::name_of_the_level;
    let (before, now) = (level(ended.level_before), level(ended.level_now));
    if before == now {
        format!("{name} stays at “{now}”.")
    } else {
        format!("{name} went from “{before}” to “{now}”.")
    }
}

pub fn items_made(ended: &Ended, today: Date) -> String {
    let made = match ended.items_made {
        0 => return "No practice item this time.".to_string(),
        1 => "1 practice item made.",
        count => &format!("{count} practice items made."),
    };
    let day = ended.first_comes_back.as_deref();
    let day = day.and_then(|day| day.parse::<Date>().ok());
    match day.map(|day| on_the_day(day, today)) {
        Some(day) if ended.items_made == 1 => format!("{made} It comes back {day}."),
        Some(day) => format!("{made} The first comes back {day}."),
        None => made.to_string(),
    }
}

fn on_the_day(day: Date, today: Date) -> String {
    match (day - today).get_days() {
        ..=0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        days if days < A_WEEK => format!("on {}", day.strftime("%A")),
        _ => format!("on {}", day.strftime("%B %-d")),
    }
}

pub fn cant_save_this_note(error: &str) -> String {
    format!("tako can't save this note: {error}")
}

pub fn cant_suggest(error: &str) -> String {
    format!("tako can't read what to suggest: {error}")
}

pub fn cant_dismiss(error: &str) -> String {
    format!("tako can't take it away: {error}")
}

pub fn cant_start(error: &str) -> String {
    format!("tako can't start this session: {error}")
}

pub fn couldnt_go_on(error: &str) -> String {
    super::task::tako_couldnt("go on", error)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use tako_protocol::storage::RepoId;

    use super::*;

    fn topic(name: &str, files: &[&str]) -> Topic {
        Topic {
            name: name.to_string(),
            repo: Some(RepoId("github.com/acme/api".to_string())),
            files: files.iter().map(ToString::to_string).collect(),
            concepts: Vec::new(),
        }
    }

    fn row(why: WhySuggested) -> Suggestion {
        Suggestion {
            topic: topic("lib/cache.ts", &["lib/cache.ts"]),
            why,
        }
    }

    #[test]
    fn a_row_says_why_it_is_there() {
        let now: Timestamp = "2026-12-31T12:00:00Z".parse().unwrap();
        let says = |own: WhySuggested| why(&row(own), now, &TimeZone::UTC);
        let at = |day: &str| format!("{day}T10:00:00Z");
        for (own, expected) in [
            (
                WhySuggested::StillUnclear {
                    note: tako_protocol::note::NoteId("a".to_string()),
                    at: at("2026-12-28"),
                },
                "Your last line. You wrote it on Monday.",
            ),
            (
                WhySuggested::JustShipped {
                    at: at("2026-12-30"),
                },
                "You shipped it yesterday.",
            ),
            (
                WhySuggested::Skipped {
                    debt: "d1".to_string(),
                    question: Question::Guess,
                    at: at("2026-12-13"),
                },
                "Your oldest skip, from 18 days ago.",
            ),
            (
                WhySuggested::BlackBox { times: 6 },
                "Arms changed it 6 times. You never read it.",
            ),
            (
                WhySuggested::TooHard { items: 1 },
                "You marked 1 practice item Too hard.",
            ),
            (
                WhySuggested::Stale { items: 3 },
                "3 practice items have gone stale.",
            ),
            (
                WhySuggested::WeakestAbility {
                    ability: Ability::Debugging,
                    right: Share {
                        answers: 5,
                        percent: Some(40),
                    },
                },
                "Right 2 of 5 times in lib/cache.ts.",
            ),
        ] {
            assert_eq!(says(own), expected);
        }
    }

    #[test]
    fn a_skip_and_an_ability_have_their_own_title() {
        let skip = row(WhySuggested::Skipped {
            debt: "d1".to_string(),
            question: Question::Guess,
            at: String::new(),
        });
        assert_eq!(title(&skip), "Skipped: guess on cache.ts");
        let weak = row(WhySuggested::WeakestAbility {
            ability: Ability::Debugging,
            right: Share {
                answers: 5,
                percent: Some(40),
            },
        });
        assert_eq!(title(&weak), "Finding the cause of a problem");
        let black_box = row(WhySuggested::BlackBox { times: 2 });
        assert_eq!(title(&black_box), "lib/cache.ts");
    }

    #[test]
    fn a_minute_that_began_still_counts_as_left() {
        assert_eq!(min_left(25 * 60), "25 min left");
        assert_eq!(min_left(24 * 60 + 1), "25 min left");
        assert_eq!(paused(18 * 60), "Paused · 18 min left");
    }

    #[test]
    fn what_the_researcher_read_shows_only_what_there_is() {
        let topic = topic("How the retry sends a key", &[]);
        let says = |files, pages| what_it_read(&topic, files, pages);
        assert_eq!(says(0, 0), "How the retry sends a key");
        assert_eq!(says(2, 1), "How the retry sends a key · 2 files, 1 page");
        assert_eq!(says(1, 0), "How the retry sends a key · 1 file");
    }

    #[test]
    fn the_end_says_how_your_level_moved_and_what_comes_back() {
        let today = date(2026, 12, 28);
        let ended = |before, now, items_made, day: Option<&str>| Ended {
            level_before: before,
            level_now: now,
            items_made,
            first_comes_back: day.map(str::to_string),
        };
        let topic = topic("Retries", &[]);
        let moved = how_it_moved(&topic, &ended(3, 4, 0, None));
        assert_eq!(moved, "Retries went from “Getting there” to “You know it”.");
        let stays = how_it_moved(&topic, &ended(2, 3, 0, None));
        assert_eq!(stays, "Retries stays at “Getting there”.");
        assert_eq!(
            items_made(&ended(3, 4, 2, Some("2027-01-01")), today),
            "2 practice items made. The first comes back on Friday."
        );
        assert_eq!(
            items_made(&ended(3, 4, 1, Some("2026-12-29")), today),
            "1 practice item made. It comes back tomorrow."
        );
        assert_eq!(
            items_made(&ended(3, 4, 0, None), today),
            "No practice item this time."
        );
        assert_eq!(done_in(23 * 60 - 5), "Done in 23 minutes.");
        assert_eq!(done_in(0), "Done in 1 minute.");
    }

    #[test]
    fn what_a_right_answer_cleared_is_one_line() {
        let skip = |about: Option<&str>| ClearedSkip {
            question: Question::Guess,
            about: about.map(str::to_string),
        };
        assert_eq!(off_your_ledger(&[]), None);
        assert_eq!(
            off_your_ledger(&[skip(Some("lib/cache.ts"))]).unwrap(),
            "Off your ledger: 1 skipped guess on cache.ts."
        );
        assert_eq!(
            off_your_ledger(&[skip(None), skip(Some("a.ts"))]).unwrap(),
            "Off your ledger: 1 skipped guess, 1 skipped guess on a.ts."
        );
    }
}
