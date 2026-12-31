use tako_protocol::practice::ItemRef;

use super::item::{Format, Item, ItemState, Source};
use super::queue::Waiting;
use super::ready::Now;

const LOWEST_CHANCE: f32 = 0.6;
const MOST_WORDS: usize = 60;
const MOST_LINES: usize = 8;
const PERCENT: f32 = 100.0;

#[derive(Debug)]
pub struct Fitting {
    pub waiting: Waiting,
    chance: f32,
}

impl Fitting {
    pub fn of(waiting: Waiting, now: &Now, seen: &[ItemRef]) -> Option<Fitting> {
        let known = waiting.turn.known.filter(|_| waiting.turn.is_ready(now))?;
        let chance = known.chance_to_know_it(now.at);
        let was_seen = seen
            .iter()
            .any(|own| own.repo == waiting.repo && own.name == waiting.name);
        let fits = chance >= LOWEST_CHANCE && !was_seen && takes_a_tap(&waiting.item);
        fits.then_some(Fitting { waiting, chance })
    }
}

pub fn closest_to(aim: f32, fitting: Vec<Fitting>) -> Option<Waiting> {
    let percent_away = |own: &Fitting| ((own.chance - aim).abs() * PERCENT).round();
    let closest = fitting.into_iter().min_by(|one, other| {
        let by_distance = percent_away(one).total_cmp(&percent_away(other));
        by_distance.then_with(|| one.chance.total_cmp(&other.chance))
    });
    closest.map(|own| own.waiting)
}

fn takes_a_tap(item: &Item) -> bool {
    let has_a_tap = item.head.format.has_choices() || item.head.format == Format::Flashcard;
    let has_changed = item.head.state == Some(ItemState::Changed);
    has_a_tap && !has_changed && is_short(item)
}

fn is_short(item: &Item) -> bool {
    let head = &item.head;
    let rest = match head.format {
        Format::Flashcard => std::slice::from_ref(&item.answer),
        _ => &head.choices,
    };
    let texts = rest.iter().chain([&item.question]);
    let words: usize = texts.map(|text| text.split_whitespace().count()).sum();
    let error = match &head.source {
        Source::Error(fixed) => Some(&fixed.error),
        _ => None,
    };
    let blocks = head.code.iter().chain(error);
    let lines: usize = blocks.map(|text| text.lines().count()).sum();
    words <= MOST_WORDS && lines <= MOST_LINES
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use jiff::Timestamp;
    use jiff::tz::TimeZone;

    use super::super::aim::aim;
    use super::super::fixed_error::FixedError;
    use super::super::item::samples::why_a_key;
    use super::super::ready::{Drills, Turn};
    use super::super::reviews::Rating;
    use super::super::source_lines::SourceLines;
    use super::*;

    fn item() -> Item {
        let lines = SourceLines::new("client.ts", "1-2".parse().unwrap(), "send(key)");
        why_a_key(Source::Code(lines))
    }

    fn known_at(percent: u8) -> Fitting {
        let now = Now {
            at: Timestamp::UNIX_EPOCH,
            zone: &TimeZone::UTC,
            drills: Drills::Off,
        };
        let turn = Turn::of(&item(), now.at, &[], &now).unwrap();
        Fitting {
            waiting: Waiting {
                repo: None,
                name: percent.to_string(),
                path: PathBuf::new(),
                item: item(),
                turn,
                command: None,
            },
            chance: f32::from(percent) / PERCENT,
        }
    }

    fn picked(aim: f32, percents: impl IntoIterator<Item = u8>) -> u8 {
        let fitting = percents.into_iter().map(known_at).collect();
        closest_to(aim, fitting).unwrap().name.parse().unwrap()
    }

    #[test]
    fn the_closest_one_comes_next_and_the_one_you_may_forget_wins_a_tie() {
        assert_eq!(picked(0.85, [61, 83, 99]), 83);
        assert_eq!(picked(0.95, [61, 83, 99]), 99);
        assert_eq!(picked(0.85, [90, 80]), 80);
        assert!(closest_to(0.85, Vec::new()).is_none());
    }

    #[test]
    fn someone_who_knows_what_fsrs_says_gets_about_85_percent_right() {
        let mut dice: u32 = 7;
        let mut roll = || {
            dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
            u8::try_from((dice >> 16) % 100).unwrap()
        };
        let mut newest_first = Vec::new();
        for _ in 0..500 {
            let mut ready: Vec<u8> = (0..12).map(|_| 60 + roll() % 36).collect();
            for _ in 0..3 {
                let percent = picked(aim(newest_first.iter().copied()), ready.clone());
                ready.retain(|own| *own != percent);
                let rating = if roll() < percent {
                    Rating::Good
                } else {
                    Rating::Again
                };
                newest_first.insert(0, rating);
            }
        }
        let right = newest_first.iter().filter(|own| **own == Rating::Good);
        let percent = right.count() * 100 / newest_first.len();
        assert!((80..=90).contains(&percent), "{percent}% right");
    }

    #[test]
    fn only_a_format_with_one_tap_fits() {
        for (format, fits) in [
            (Format::MultipleChoice, true),
            (Format::Trace, true),
            (Format::BreakIt, true),
            (Format::Flashcard, true),
            (Format::OrderLines, false),
            (Format::Explain, false),
            (Format::Coding, false),
            (Format::Drill, false),
        ] {
            let mut own = item();
            own.head.format = format;
            assert_eq!(takes_a_tap(&own), fits, "{format:?}");
        }
        let mut changed = item();
        changed.head.state = Some(ItemState::Changed);
        assert!(!takes_a_tap(&changed));
    }

    #[test]
    fn a_long_item_doesnt_fit() {
        let words = |count: usize| "word ".repeat(count);
        let mut own = item();
        own.head.choices = vec![words(20), words(20)];
        own.question = words(20);
        assert!(is_short(&own));
        own.question = words(21);
        assert!(!is_short(&own));
        own.head.format = Format::Flashcard;
        own.answer = words(39);
        assert!(is_short(&own));
        own.answer = words(40);
        assert!(!is_short(&own));
        own.answer = words(1);
        own.head.code = Some("line\n".repeat(8));
        assert!(is_short(&own));
        own.head.source = Source::Error(FixedError {
            error: "expected 200".to_string(),
            fix: String::new(),
            passed_with: "npm test".to_string(),
        });
        assert!(!is_short(&own));
    }
}
