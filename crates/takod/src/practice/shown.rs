use tako_protocol::practice::{Asks, Format, ItemRef, ItemSource, PracticeItem, RatingDays};

use super::days::Known;
use super::item::{Item, ItemState, Source};
use super::queue::Waiting;
use super::ready::Now;
use super::reviews::Rating;
use super::source_lines::SourceLines;

pub fn shown(waiting: &Waiting, now: &Now) -> PracticeItem {
    let Waiting {
        repo, name, item, ..
    } = waiting;
    let has_changed = item.head.state == Some(ItemState::Changed);
    PracticeItem {
        item: ItemRef {
            repo: repo.clone(),
            name: name.clone(),
        },
        format: item.head.format,
        question: item.question.clone(),
        code: item.head.code.clone().filter(|_| !has_changed),
        error: match &item.head.source {
            Source::Error(fixed) => Some(fixed.error.clone()),
            _ => None,
        },
        has_changed,
        asks: if has_changed {
            Asks::Words
        } else {
            asks(waiting, now)
        },
        source: source(&item.head.source),
        read_this: item.head.read_this.clone(),
    }
}

fn asks(waiting: &Waiting, now: &Now) -> Asks {
    let head = &waiting.item.head;
    match head.format {
        Format::Flashcard => Asks::Rating {
            back: waiting.item.answer.clone(),
            days: rating_days(waiting.turn.known, now),
        },
        Format::Drill if head.code.is_some() => Asks::Drill {
            command: waiting.command.clone(),
        },
        Format::Explain | Format::Drill => Asks::Words,
        Format::Trace | Format::MultipleChoice | Format::BreakIt => Asks::Choice {
            choices: head.choices.clone(),
        },
        Format::OrderLines => Asks::Order {
            lines: mixed(&waiting.item, waiting.turn.known),
        },
        Format::Coding => Asks::Gap {
            command: waiting.command.clone(),
        },
    }
}

pub fn next_day(known: Option<Known>, rating: Rating, now: &Now) -> Option<String> {
    let next = Known::next(known, rating, now.at, now.zone).ok()?;
    Some(next.due.to_string())
}

pub fn rating_days(known: Option<Known>, now: &Now) -> RatingDays {
    let after = |rating| next_day(known, rating, now).unwrap_or_default();
    RatingDays {
        forgot: after(Rating::Again),
        with_effort: after(Rating::Good),
        easily: after(Rating::Easy),
    }
}

fn source(source: &Source) -> ItemSource {
    let lines = |lines: &SourceLines| ItemSource::Lines {
        path: lines.path.clone(),
        lines: lines.lines.to_string(),
        commit: lines.commit.clone(),
    };
    match source {
        Source::Code(own) | Source::Test { test: own, .. } => lines(own),
        Source::Doc { doc, .. } => ItemSource::Page { url: doc.clone() },
        Source::Error(fixed) => ItemSource::Command {
            command: fixed.passed_with.clone(),
        },
    }
}

fn mixed(item: &Item, known: Option<Known>) -> Vec<String> {
    let right = &item.head.in_order;
    let round = known.map_or(String::new(), |known| known.due.to_string());
    let mut lines: Vec<(usize, &String)> = right.iter().enumerate().collect();
    lines.sort_by_cached_key(|(at, line)| {
        let place = format!("{} {round} {at} {line}", item.question);
        *blake3::hash(place.as_bytes()).as_bytes()
    });
    let mut lines: Vec<String> = lines.into_iter().map(|(_, line)| line.clone()).collect();
    if lines == *right {
        lines.rotate_left(1);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::super::item::samples::why_a_key;
    use super::*;

    #[test]
    fn the_lines_never_start_in_their_right_order() {
        let lines = SourceLines::new("client.ts", "1-2".parse().unwrap(), "send(key)");
        let mut item = why_a_key(Source::Code(lines));
        item.head.in_order = ["a", "b", "c"].map(str::to_string).to_vec();
        for number in 0..50 {
            item.question = format!("Question {number}?");
            let mut lines = mixed(&item, None);
            assert_ne!(lines, item.head.in_order);
            assert_eq!(lines, mixed(&item, None));
            lines.sort();
            assert_eq!(lines, item.head.in_order);
        }
    }
}
