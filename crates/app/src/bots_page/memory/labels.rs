use jiff::ZonedDateTime;
use tako_protocol::bot::{
    BotId, FactSource, KnownFact, MemoryChange, MemoryDid, WaitingChange, WaitingFact,
};
use tako_terminal::visible;

use crate::bots_page::labels::{name, on_a_day, when_in_the_list};
use crate::labels::push::with_a_capital;

pub const WAITS_FOR_YOU: &str = "Waits for you";
pub const WHAT_IT_KNOWS: &str = "What it knows";
pub const HISTORY: &str = "History";
pub const ALL_BOTS: &str = "All bots";
pub const WHOSE_HISTORY: &str = "Whose history";
pub const KEEP: &str = "Keep";
pub const KEEP_ANYWAY: &str = "Keep anyway";
pub const KEEP_YOUR_WORDS: &str = "Keep with your words";
pub const DROP: &str = "Drop";
pub const EDIT: &str = "Edit";
pub const FORGET: &str = "Forget";
pub const FORGET_IT: &str = "Forget it";
pub const KEEP_IT: &str = "Keep it";
pub const CANCEL: &str = "Cancel";
pub const SAVE: &str = "Save";
pub const UNDO: &str = "Undo";
pub const NOW: &str = "Now";
pub const ABOUT: &str = "About";
pub const WHOLE_FACT: &str = "The whole fact";
pub const AN_ORDER: &str = "This reads like an order, not a fact. Drop it unless you wrote it.";
pub const HOW_IT_TIDIES: &str =
    "After 10 changes, your agent merges facts that say the same. It costs a few tokens.";
pub const NOTHING_YET: &str = "Nothing in its memory yet";
pub const FROM_YOUR_CHATS: &str = "It saves what it learns from your chats.";
pub const ELSEWHERE: &str = "What it learns from anywhere else waits here for you.";
pub const REVIEW_TITLE: &str = "Memory to review";
pub const WHAT_THEY_LEARNED: &str = "What your bots learned. Facts from outside wait for your OK.";
pub const WHAT_WAITS: &str = "Only facts from outside wait here: webhooks, email, the web. Facts from your own chats save right away.";
pub const NOTHING_WAITS: &str = "No fact waits for you.";

pub fn waiting(facts: usize) -> String {
    format!("{facts} waiting")
}

pub fn wait_for_you(facts: usize) -> String {
    match facts {
        1 => "1 fact waits for you".to_string(),
        facts => format!("{facts} facts wait for you"),
    }
}

pub fn what_changes(fact: &WaitingFact) -> String {
    let what = match fact.change {
        WaitingChange::Add => "New",
        WaitingChange::Replace(_) => "Changes a fact",
        WaitingChange::Remove(_) => "Forgets a fact",
    };
    format!("{what} · {}", came_from(fact.from.as_deref()))
}

pub fn came_from(from: Option<&str>) -> String {
    match from {
        Some(from) => visible(&format!("from {from}")),
        None => "from outside".to_string(),
    }
}

pub fn quoted(text: &str) -> String {
    format!("“{}”", visible(text))
}

pub fn used(fact: &KnownFact, now: &ZonedDateTime) -> String {
    let when = when_in_the_list(&fact.last_used, now);
    let is_today = when == "now" || when.contains(':');
    format!("used {}", if is_today { "today" } else { &when })
}

pub fn what_it_says(fact: &KnownFact) -> String {
    let first = visible(fact.text.trim().lines().next().unwrap_or_default());
    match (&fact.stale, fact.source) {
        (Some(why), _) => visible(&format!("Out of date: {why}")),
        (None, FactSource::Answer) => format!("Your answer: {first}"),
        (None, FactSource::Chat | FactSource::Outside) => first,
    }
}

pub fn learned(fact: &KnownFact, now: &ZonedDateTime) -> String {
    let from = match fact.source {
        FactSource::Chat => "From your chat".to_string(),
        FactSource::Answer => "Your answer".to_string(),
        FactSource::Outside => with_a_capital(&came_from(fact.from.as_deref())),
    };
    let when = on_a_day(&fact.created, now);
    let day = when.split(" at ").next().unwrap_or(&when);
    match day {
        "today" | "yesterday" => format!("{from} {day}"),
        day => format!("{from} on {day}"),
    }
}

pub fn when_it_changed(change: &MemoryChange, now: &ZonedDateTime) -> String {
    let when = on_a_day(&change.when, now);
    match when.split_once(" at ") {
        Some(("today", time)) => format!("Today {time}"),
        Some(("yesterday", _)) => "Yesterday".to_string(),
        _ => when_in_the_list(&change.when, now),
    }
}

pub fn what_it_did(change: &MemoryChange) -> String {
    let about = quoted(&change.about);
    match change.did {
        MemoryDid::Saved => format!("Saved from your chat: {about}"),
        MemoryDid::Changed => format!("Changed {about}"),
        MemoryDid::Forgot => format!("Forgot {about}"),
        MemoryDid::Kept => format!("You kept {about}"),
        MemoryDid::Dropped => format!("You dropped {about}"),
        MemoryDid::TidiedUp => format!("tako tidied up: {}", visible(&change.about)),
        MemoryDid::TookBack => format!("You took back {about}"),
    }
}

pub fn whose(only: Option<&BotId>) -> String {
    only.map_or(ALL_BOTS.to_string(), name)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::bots_page::samples;

    fn fact(source: &str, created: &str) -> KnownFact {
        serde_json::from_value(json!({
            "name": "log", "description": "Where is the log?", "text": "In CI.\nUnder deploy.",
            "source": source, "from": "the web", "created": created, "last_used": created,
            "stale": null,
        }))
        .unwrap()
    }

    fn change(when: &str, did: &str) -> MemoryChange {
        serde_json::from_value(json!({
            "bot": {"repo": null, "name": "pr-watcher"}, "change": "1a2b",
            "when": when, "did": did, "about": "Use UTC",
        }))
        .unwrap()
    }

    #[test]
    fn a_fact_says_when_it_was_used_and_where_it_came_from() {
        let now = samples::NOW.parse().unwrap();
        let today = fact("answer", "2026-12-18T09:00:00Z");
        assert_eq!(used(&today, &now), "used today");
        assert_eq!(learned(&today, &now), "Your answer today");
        assert_eq!(what_it_says(&today), "Your answer: In CI.");
        let old = fact("outside", "2026-11-03T09:00:00Z");
        assert_eq!(used(&old, &now), "used 3 Nov");
        assert_eq!(learned(&old, &now), "From the web on Tue 3 Nov");
        let stale = KnownFact {
            stale: Some("#420 moved it.".to_string()),
            ..old
        };
        assert_eq!(what_it_says(&stale), "Out of date: #420 moved it.");
    }

    #[test]
    fn a_change_says_when_and_who_made_it() {
        let now = samples::NOW.parse().unwrap();
        let when = |when: &str| when_it_changed(&change(when, "kept"), &now);
        assert_eq!(when("2026-12-18T09:12:00Z"), "Today 09:12");
        assert_eq!(when("2026-12-17T09:12:00Z"), "Yesterday");
        assert_eq!(when("2026-12-14T09:12:00Z"), "Mon");
        let did = |did: &str| what_it_did(&change("2026-12-18T09:12:00Z", did));
        assert_eq!(did("kept"), "You kept “Use UTC”");
        assert_eq!(did("tidied_up"), "tako tidied up: Use UTC");
    }
}
