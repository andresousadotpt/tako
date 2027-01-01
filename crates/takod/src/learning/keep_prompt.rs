use tako_protocol::learner::Ability;
use tako_protocol::learning_session::{Topic, YouSaid};
use tako_protocol::task::{Compare, Confidence, GuessPart, ResultPart};

use super::keep::MayBecomeAnItem;
use crate::learning_session::AnsweredFirst;
use crate::practice::{Drills, FixedError, MadeFrom};

const KEEP: &str = "\
The task is done. Keep what's worth remembering.

1. {tags}
2. Make practice items with tako's `item_add` tool, only from the list below. None is fine.

Then end your turn.";
const HOW: &str = "\
- Ask for a reason or a concept, not for a place. \"Why does it reuse sessions?\", not \"Which file has the sessions?\"
- Keep the answer in one or two short sentences. The source must show it. When you only reasoned it, make no item.
- When the item is about a bug that this task fixed, its source is the old lines: send `before_the_fix`. The fixed lines don't show what was wrong.
- Pick the format from what there is to know. A fact: `flashcard`. A reason: `explain`. What code does: `trace`. How a change fits together: `order_lines`. Which way is better: `multiple_choice`. A skill: `coding`. What breaks: `break_it`.
- When tako says no to an item, fix what it says. When it says there's no item, go on.";
const DRILL: &str = "\
- The user turned on no-AI drills: they write a small function again from memory. When a line is about one with a body of 15 lines at most, `drill` fits it best. Make one at most.";
const NOTHING: &str = "\
The task is done. Nothing in it surprised the user, so make no practice item.

{tags} Then end your turn.";
const TAG_THE_CHANGES: &str =
    "Call tako's `concept_tag` tool once for each concept that the changed files are about.";
const THE_EXERCISE_GOES_AWAY: &str = "\
- This was a learning session. The code that the user wrote in it is an exercise, and it goes away. Never use it as a source. Use code that was there before, or a page that an arm read.";
const ONE_MORE: &str = "\
Something else happened in this task. Make a practice item from it with tako's `item_add` tool, when no item asks about it yet. Then end your turn.";

pub enum Tags<'a> {
    ChangedFiles,
    Topic(&'a Topic),
}

impl Tags<'_> {
    fn in_words(&self) -> String {
        let Tags::Topic(topic) = self else {
            return TAG_THE_CHANGES.to_string();
        };
        let concepts = match topic.concepts.as_slice() {
            [] => format!("the concept of this session, which is {}", topic.name),
            concepts => format!("each of these concepts: {}", concepts.join(", ")),
        };
        let files = match topic.files.as_slice() {
            [] => "Name no files.".to_string(),
            files => format!("Name only these files: {}.", files.join(", ")),
        };
        format!("Call tako's `concept_tag` tool once for {concepts}. {files}")
    }

    fn how(&self) -> String {
        match self {
            Tags::ChangedFiles => HOW.to_string(),
            Tags::Topic(_) => format!("{HOW}\n{THE_EXERCISE_GOES_AWAY}"),
        }
    }
}

pub fn keep(
    may_become: &[MayBecomeAnItem],
    most: usize,
    weakest: Ability,
    drills: Drills,
    tags: Tags<'_>,
) -> String {
    let with_the_tags = |text: &str| text.replace("{tags}", &tags.in_words());
    if may_become.is_empty() {
        return with_the_tags(NOTHING);
    }
    let how = tags.how();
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
        with_the_tags(KEEP),
        list(may_become, most),
        format!("# How\n\n{how}\n- The user needs practice in {weakest}. When two formats fit, pick the one that trains it.{drill}"),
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
        "The user explained this, and one thing was missing.\nThe question was: {question}\nTheir sentence: {sentence}\nThe gap: {gap}"
    )
}

pub fn skipped(question: &str) -> String {
    format!(
        "This change is high stakes, and the user didn't explain it.\nThe question was: {question}"
    )
}

pub fn skipped_the_idea(question: &str) -> String {
    format!("The user was asked to explain the idea, and skipped it.\nThe question was: {question}")
}

pub fn answered_first(answer: &AnsweredFirst) -> String {
    let AnsweredFirst {
        question,
        answer,
        you,
        confidence,
    } = answer;
    let you = match you {
        YouSaid::Right => "right",
        YouSaid::Wrong => "wrong",
        YouSaid::DontKnow => "that they don't know",
    };
    let was = match confidence {
        None => String::new(),
        Some(Confidence::Guessing) => ", and was guessing".to_string(),
        Some(Confidence::FairlySure) => ", and was fairly sure".to_string(),
        Some(Confidence::Certain) => ", and was certain".to_string(),
    };
    format!(
        "Before the session taught it, the user answered a question.\nThe question was: {question}\nThe answer is: {answer}\nThe user said: {you}{was}."
    )
}

pub fn is_unclear(line: &str) -> String {
    format!("The user wrote what is still unclear to them: {line}")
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
            Tags::ChangedFiles,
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
            let text = keep(
                &[a_surprise("Why?")],
                3,
                Ability::Reading,
                drills,
                Tags::ChangedFiles,
            );
            assert_eq!(text.contains("`drill`"), hears, "{text}");
        }
    }

    #[test]
    fn with_no_surprise_it_only_tags() {
        let text = keep(&[], 3, Ability::Reading, Drills::On, Tags::ChangedFiles);
        assert!(text.contains("concept_tag") && !text.contains("item_add"));
    }

    #[test]
    fn after_a_learning_session_it_tags_the_topic_and_never_uses_the_exercise() {
        let topic = Topic {
            name: "How a retry works".to_string(),
            repo: None,
            files: vec!["retry.ts".to_string()],
            concepts: vec!["idempotency".to_string()],
        };
        let of = |own: &[MayBecomeAnItem]| {
            keep(own, 3, Ability::Reading, Drills::Off, Tags::Topic(&topic))
        };
        for text in [of(&[]), of(&[a_surprise("Why?")])] {
            assert!(text.contains("these concepts: idempotency. Name only these files: retry.ts."));
            assert!(
                !text.contains("changed files") && !text.contains("{tags}"),
                "{text}"
            );
        }
        assert!(of(&[a_surprise("Why?")]).contains("is an exercise"));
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
