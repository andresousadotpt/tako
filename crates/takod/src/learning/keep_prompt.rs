use tako_protocol::learner::Ability;
use tako_protocol::task::{Compare, Confidence, GuessPart, ResultPart};

use super::keep::MayBecomeAnItem;
use crate::practice::{Drills, FixedError, MadeFrom};

const KEEP: &str = "\
The task is done. Keep what's worth remembering.

1. Call tako's `concept_tag` tool once for each concept that the changed files are about.
2. Make practice items with tako's `item_add` tool, only from the list below. None is fine.

Then end your turn.";
const HOW: &str = "\
- Ask for a reason or a concept, not for a place. \"Why does it reuse sessions?\", not \"Which file has the sessions?\"
- Keep the answer in one or two short sentences. The source must show it. When you only reasoned it, make no item.
- Pick the format from what there is to know. A fact: `flashcard`. A reason: `explain`. What code does: `trace`. How a change fits together: `order_lines`. Which way is better: `multiple_choice`. A skill: `coding`. What breaks: `break_it`.
- When tako says no to an item, fix what it says. When it says there's no item, go on.";
const DRILL: &str = "\
- The user turned on no-AI drills: they write a small function again from memory. When a line is about one with a body of 15 lines at most, `drill` fits it best. Make one at most.";
const NOTHING: &str = "\
The task is done. Nothing in it surprised the user, so make no practice item.

Call tako's `concept_tag` tool once for each concept that the changed files are about. Then end your turn.";
const ONE_MORE: &str = "\
Something else happened in this task. Make a practice item from it with tako's `item_add` tool, when no item asks about it yet. Then end your turn.";

pub fn keep(
    may_become: &[MayBecomeAnItem],
    most: usize,
    weakest: Ability,
    drills: Drills,
) -> String {
    if may_become.is_empty() {
        return NOTHING.to_string();
    }
    let weakest = match weakest {
        Ability::Understanding => "understanding how the parts work together",
        Ability::Reading => "reading code",
        Ability::Debugging => "finding the cause of a problem",
    };
    let drill = match drills {
        Drills::On => format!("\n{DRILL}"),
        Drills::Off => String::new(),
    };
    [
        KEEP.to_string(),
        list(may_become, most),
        format!("# How\n\n{HOW}\n- The user needs practice in {weakest}. When two formats fit, pick the one that trains it.{drill}"),
    ]
    .join("\n\n")
}

pub fn one_more(may_become: &[MayBecomeAnItem], most: usize) -> String {
    format!("{ONE_MORE}\n\n{}", list(may_become, most))
}

fn list(may_become: &[MayBecomeAnItem], most: usize) -> String {
    let lines = may_become.iter().enumerate();
    let lines = lines.filter(|(_, own)| !own.is_an_item).map(|(at, own)| {
        format!(
            "{}. {}\n\n{}",
            at + 1,
            indented(&own.what_happened),
            indented_whole(what_to_make(own.from))
        )
    });
    let lines: Vec<String> = lines.collect();
    let most = match most {
        1 => "1 item at most.".to_string(),
        most => format!("{most} items at most, and one for each line."),
    };
    format!(
        "# What may become an item\n\n{most}\n\n{}",
        lines.join("\n")
    )
}

fn what_to_make(from: MadeFrom) -> &'static str {
    match from {
        MadeFrom::Surprise => "Always make this one. Ask about what they got wrong.",
        MadeFrom::LuckyGuess => "They guessed it. Ask for the reason, in a light way.",
        MadeFrom::Missed => "Ask only about the part they missed.",
        MadeFrom::New => "This is new to them. Start the answer with what they need to know first.",
        MadeFrom::FixedError => {
            "An arm hit this error and fixed it. Ask what caused it, with the source `error`. The user sees the error, and the fix stays hidden until they answer, so never name it in the question. `multiple_choice` works best. Make none when it teaches no concept, like a typo."
        }
        MadeFrom::YourNote => "Ask about it only when the source can show the answer.",
    }
}

fn indented(text: &str) -> String {
    text.replace('\n', "\n    ")
}

fn indented_whole(text: &str) -> String {
    format!("    {}", indented(text))
}

pub fn compared(compare: &Compare) -> String {
    let how_sure = match compare.confidence {
        None => "The user had no guess.",
        Some(Confidence::Guessing) => "The user was guessing.",
        Some(Confidence::FairlySure) => "The user was fairly sure.",
        Some(Confidence::Certain) => "The user was certain.",
    };
    let mut lines = vec![
        format!("The question was: {}", compare.question),
        how_sure.to_string(),
    ];
    let guess = |part: &GuessPart| marked(&part.text, part.right, "right", "wrong");
    lines.extend(parts("Their guess", compare.guess.iter().map(guess)));
    let result = |part: &ResultPart| marked(&part.text, part.surprise, "a surprise", "expected");
    lines.extend(parts("What happened", compare.result.iter().map(result)));
    if !compare.why.is_empty() {
        lines.push(format!("Why it matters: {}", compare.why));
    }
    if let Some(follow_up) = &compare.follow_up {
        lines.push(format!("A question for later: {follow_up}"));
    }
    lines.join("\n")
}

fn marked(text: &str, is_so: bool, yes: &str, no: &str) -> String {
    format!("{text} ({})", if is_so { yes } else { no })
}

fn parts(name: &str, parts: impl Iterator<Item = String>) -> Option<String> {
    let parts: Vec<String> = parts.collect();
    (!parts.is_empty()).then(|| format!("{name}: {}", parts.join(", ")))
}

pub fn has_a_gap(question: &str, sentence: &str, gap: &str) -> String {
    format!(
        "The user explained this change, and one thing was missing.\nThe question was: {question}\nTheir sentence: {sentence}\nThe gap: {gap}"
    )
}

pub fn skipped(question: &str) -> String {
    format!(
        "This change is high stakes, and the user didn't explain it.\nThe question was: {question}"
    )
}

pub fn noted(line: &str) -> String {
    format!("The user wrote what surprised them: {line}")
}

pub fn fixed(fixed: &FixedError) -> String {
    let FixedError {
        error,
        fix,
        passed_with,
    } = fixed;
    format!(
        "`{passed_with}` failed:\n\n```\n{error}\n```\n\nIt passed after this change:\n\n```diff\n{fix}\n```"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_surprise(text: &str) -> MayBecomeAnItem {
        MayBecomeAnItem::new(MadeFrom::Surprise, text.to_string())
    }

    #[test]
    fn the_scribe_hears_what_may_become_an_item() {
        let text = keep(
            &[a_surprise("Question: Why?\nThe user was certain.")],
            3,
            Ability::Debugging,
            Drills::Off,
        );
        assert!(
            text.contains("1. Question: Why?\n    The user was certain.\n\n    Always make"),
            "{text}"
        );
        assert!(text.contains("3 items at most"), "{text}");
        assert!(text.contains("finding the cause"), "{text}");
    }

    #[test]
    fn the_scribe_hears_of_drills_only_when_they_are_on() {
        for (drills, hears) in [(Drills::On, true), (Drills::Off, false)] {
            let text = keep(&[a_surprise("Why?")], 3, Ability::Reading, drills);
            assert_eq!(text.contains("`drill`"), hears, "{text}");
        }
    }

    #[test]
    fn with_no_surprise_it_only_tags() {
        let text = keep(&[], 3, Ability::Reading, Drills::On);
        assert!(text.contains("concept_tag") && !text.contains("item_add"));
    }

    #[test]
    fn a_line_that_is_an_item_already_leaves_the_others_their_number() {
        let mut first = a_surprise("The first.");
        first.is_an_item = true;
        let text = one_more(&[first, a_surprise("The second.")], 1);
        assert!(!text.contains("The first."), "{text}");
        assert!(text.contains("2. The second."), "{text}");
        assert!(text.contains("1 item at most."), "{text}");
    }
}
