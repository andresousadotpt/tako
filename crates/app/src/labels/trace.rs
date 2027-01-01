use std::path::Path;

use tako_protocol::guess::{AnswerWith, Guess, GuessAnswer, GuessState};
use tako_protocol::learning_session::{PretestScore, Topic};
use tako_protocol::trace::{Hop, HowFound, MapFile, Trace};
use tako_terminal::visible;

use super::guess::sure;
use super::learning_session::what_it_read;
use super::thousands;

pub const MAP: &str = "Map";
pub const YOUR_GOAL: &str = "Your goal";
pub const FIRST_GUESS: &str = "First guess";
pub const PRETEST: &str = "Pretest";
pub const FIND_EACH_HOP: &str = "Find each hop in the code, then click its file on the map.";
pub const HINT: &str = "Hint";
pub const SHOW_ME: &str = "Show me";
pub const KEEP_GOING: &str = "Keep going and see.";
pub const AFTER_THE_TRACE: &str = "After the trace";
pub const NO_PATH: &str = "The Reader found no path to follow this time.";
pub const YOU_STILL_GET: &str = "You still get its map in words, and the questions after it.";
pub const TYPE_IT_OR_ASK: &str = "Type the next hop, or ask…";
pub const ITS_HERE: &str = "It's here";
pub const READ_IT: &str = "Read it";
pub const IT_IS_GONE: &str = "This file is gone.";
pub const YOU_TRACED_IT: &str = "You traced it";
pub const YOU_KNEW_IT: &str = "You knew it before";
pub const STILL_IN_FOG: &str = "Still in fog";
pub const NEXT_HOP: &str = "Next hop";
pub const START_IT: &str = "Start it";

const ASKS_WITH: [&str; 12] = [
    "What", "Where", "Which", "Who", "How", "When", "Why", "Does", "Do", "Is", "Are", "In",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    Wide,
    Narrow,
}

pub fn makes_a_map(arm: &str) -> String {
    format!("{} makes a map and picks one path", visible(arm))
}

pub fn files_of_the_map(topic: &Topic, files: usize) -> String {
    what_it_read(topic, files, 0)
}

pub fn first_guess(guess: &Guess) -> Option<(String, String)> {
    let GuessState::Guessed { answer, confidence } = &guess.state else {
        return None;
    };
    let said = match (answer, &guess.answer_with) {
        (GuessAnswer::Words { text }, _) => visible(text.trim()),
        (GuessAnswer::Choice { choice }, AnswerWith::Choice { choices }) => {
            visible(choices.get(*choice)?)
        }
        (GuessAnswer::Choice { .. }, _) => return None,
        (GuessAnswer::Files { files }, _) => {
            let paths: Vec<String> = files.iter().map(|file| visible(&file.path)).collect();
            paths.join(", ")
        }
    };
    Some((said, sure(*confidence).to_string()))
}

pub fn guessed(said: &str, sure: &str) -> String {
    format!("“{said}” {sure}")
}

pub fn score(score: PretestScore) -> String {
    let PretestScore { right, of } = score;
    if right == of {
        format!("{right} of {of}")
    } else {
        format!("{right} of {of}. That's fine: now you know what to look for")
    }
}

pub fn hop(hop: &Hop, file: &MapFile, room: Room) -> String {
    let path = match room {
        Room::Wide => file.path.as_str(),
        Room::Narrow => file_name(&file.path),
    };
    format!("{} in {}:{}", visible(&hop.name), visible(path), hop.line)
}

pub fn how_found(how: HowFound) -> &'static str {
    match how {
        HowFound::AtOnce => "found by you",
        HowFound::WithAHint => "with a hint",
        HowFound::OnTheSecondTry => "on the second try",
        HowFound::Shown => "tako showed it",
    }
}

pub fn next_hop(question: &str, room: Room) -> String {
    let question = visible(question);
    match room {
        Room::Wide => format!("{NEXT_HOP}: {}", in_a_sentence(&question)),
        Room::Narrow => question,
    }
}

fn in_a_sentence(question: &str) -> String {
    let (first, rest) = question.split_once(' ').unwrap_or((question, ""));
    if ASKS_WITH.contains(&first) {
        format!("{} {rest}", first.to_lowercase())
    } else {
        question.to_string()
    }
}

pub fn not_in(file: &MapFile, has_a_hint: bool) -> String {
    let path = visible(&file.path);
    if has_a_hint {
        format!("Not in {path}. Try once more.")
    } else {
        format!("Not in {path}. Try once more, or take a hint.")
    }
}

pub fn may_be_off(about: &str) -> String {
    format!("Your guess may be off: {}", visible(about))
}

pub fn you_found(trace: &Trace) -> String {
    format!("You found {} of {}.", trace.found(), trace.hops.len())
}

pub fn your_guess_was(said: &str, about: Option<&str>) -> String {
    let guess = format!("Your guess was “{}”.", said.trim_end_matches('.'));
    match about {
        Some(about) => format!("{guess} {}", visible(about)),
        None => guess,
    }
}

pub fn then_a_change(change: &str) -> String {
    format!(
        "Explain it back. Then a first small change: {}",
        visible(change)
    )
}

pub fn first_small_change(change: &str) -> String {
    format!("First small change: {}", visible(change))
}

pub fn map_of(arm: &str) -> String {
    format!("The {}'s map", visible(arm))
}

pub fn these_matter(read: usize, shown: usize) -> String {
    let matter = format!("These {shown} matter for your goal.");
    match read {
        0 => matter,
        1 => format!("1 file read. {matter}"),
        read => format!("{} files read. {matter}", thousands(count(read))),
    }
}

pub fn lines(lines: usize) -> String {
    match lines {
        1 => "1 line".to_string(),
        lines => format!("{} lines", thousands(count(lines))),
    }
}

fn count(number: usize) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

fn file_name(path: &str) -> &str {
    let name = Path::new(path).file_name().and_then(|name| name.to_str());
    name.unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use tako_protocol::guess::GuessedFile;
    use tako_protocol::storage::RepoId;
    use tako_protocol::task::Confidence;

    use super::*;

    fn file() -> MapFile {
        MapFile {
            repo: RepoId("github.com/acme/api".to_string()),
            path: "routes/sync.ts".to_string(),
            lines: 84,
            you_knew_it: false,
        }
    }

    fn guess(answer: GuessAnswer, answer_with: AnswerWith) -> Guess {
        Guess {
            question: "Where does a request come in?".to_string(),
            answer_with,
            state: GuessState::Guessed {
                answer,
                confidence: Confidence::FairlySure,
            },
            seconds: 9,
            arms_before: Vec::new(),
            found_by: None,
        }
    }

    #[test]
    fn a_question_follows_the_words_before_it() {
        let asks = |question: &str| next_hop(question, Room::Wide);
        assert_eq!(asks("Who gets it?"), "Next hop: who gets it?");
        assert_eq!(asks("Postgres or not?"), "Next hop: Postgres or not?");
        assert_eq!(next_hop("Who gets it?", Room::Narrow), "Who gets it?");
    }

    #[test]
    fn a_narrow_row_has_only_the_file_name() {
        let found = Hop {
            file: 0,
            line: 12,
            name: "POST /sync".to_string(),
            how: HowFound::AtOnce,
        };
        let wide = "POST /sync in routes/sync.ts:12";
        assert_eq!(hop(&found, &file(), Room::Wide), wide);
        assert_eq!(
            hop(&found, &file(), Room::Narrow),
            "POST /sync in sync.ts:12"
        );
    }

    #[test]
    fn each_kind_of_guess_has_words() {
        let said = |answer, with| first_guess(&guess(answer, with)).map(|(said, _)| said);
        let text = "The last write wins.".to_string();
        let words = GuessAnswer::Words { text: text.clone() };
        assert_eq!(said(words, AnswerWith::Words), Some(text));
        let choices = vec!["In a route".to_string(), "In a queue".to_string()];
        let choice = GuessAnswer::Choice { choice: 1 };
        let with = AnswerWith::Choice { choices };
        assert_eq!(said(choice, with), Some("In a queue".to_string()));
        let files = vec![GuessedFile {
            repo: file().repo,
            path: file().path,
        }];
        let files = GuessAnswer::Files { files };
        let path = Some("routes/sync.ts".to_string());
        assert_eq!(said(files, AnswerWith::Files), path);
    }

    #[test]
    fn no_guess_has_no_words() {
        let peeked = Guess {
            state: GuessState::Peeked,
            ..guess(GuessAnswer::Choice { choice: 0 }, AnswerWith::Words)
        };
        assert_eq!(first_guess(&peeked), None);
    }

    #[test]
    fn counts_read_well() {
        assert_eq!(lines(1), "1 line");
        assert_eq!(
            these_matter(23, 8),
            "23 files read. These 8 matter for your goal."
        );
        assert_eq!(these_matter(0, 8), "These 8 matter for your goal.");
        let all = PretestScore { right: 3, of: 3 };
        assert_eq!(score(all), "3 of 3");
    }

    #[test]
    fn a_miss_offers_a_hint_only_once() {
        assert!(not_in(&file(), false).ends_with("or take a hint."));
        assert!(!not_in(&file(), true).contains("hint"));
    }
}
