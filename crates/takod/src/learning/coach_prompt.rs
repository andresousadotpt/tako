use tako_protocol::blank::Blank;
use tako_protocol::evidence::{Evidence, EvidenceVerdict};
use tako_protocol::guess::{AnswerWith, Guess, GuessAnswer, GuessState, YES_OR_NO};
use tako_protocol::task::Confidence;

use crate::loops::prompt::HAND_OVER_AGAIN;

pub const ASK: &str = "\
The user makes one guess about this task while the arms work. Write the question.

- Ask what the change will do or where it goes, like: Where will the retry go?
- Give 3 answers that a good developer could believe. Only one can turn out right.
- Never say which one you expect, not in the question and not in your message.
- Use only what you were given. Read a file only when you can't ask without it. The user waits.

Call tako's `question_ask` tool once. Then end your turn.";
const GIVE_CHOICES: &str = "\
The loop asks the user one question while the arms work. The user picks one of 3 answers. Write the answers.

- Give 3 answers to the question below that a good developer could believe. Only one can turn out right.
- Never say which one you expect, not in your handoff either.
- Use only what you were given. Read a file only when you can't ask without it. The user waits.

Call tako's `question_ask` tool once, with the question as `text`. Then end your turn.";
const JUDGE: &str = "\
The arms are done. Put the user's guess next to what they did or found.

- Call tako's `guess_judge` tool once. Then end your turn.
- `guess` is the user's answer, cut into the parts you can check. Keep their words.
- `result` is what the arms did or found, in parts just as short. A part the user didn't expect has `surprise: true`.
- `why` says in one or two short sentences why the result matters. No praise, and no blame.
- `pins` are lines of the diff. When there is no diff, leave them out.
- Judge the idea, not the words.";
pub const ASK_WHY: &str = "\
The change is done, and it's high stakes. Before it leaves, the user says in one sentence why it's safe. Write the question.

- Ask about this diff, like: Why can't a login be sent twice now?
- The answer must be in the code, and fit in one sentence.
- Never give the answer away, not in the question and not in your message.

Call tako's `question_ask` tool once, without `choices`. Then end your turn.";
pub const ASK_REASONS: &str = "\
The change is done, and it's high stakes. Before it leaves, the user picks why it's safe out of 3 reasons. Write the question and the reasons.

- Ask about this diff, like: Why can't a login be sent twice now?
- Put 3 reasons that a good developer could believe in `reasons`, without `choices`. Exactly one is right.
- For each reason, `why` is one short sentence: what makes it safe, or what it misses. `path` and `line` are the code that proves it.
- Never give the answer away, not in the question and not in your handoff.

Call tako's `question_ask` tool once. Then end your turn.";
const CHECK: &str = "\
The user says in one sentence why this change is safe. Check it against the diff.

- Call tako's `answer_check` tool once. Then end your turn. The user waits.
- `right` is true when the sentence names the real reason. Judge the idea, not the words.
- `why` is one short sentence. When it's right, say what makes it safe. When it isn't, name the one biggest gap, not the whole answer.
- `at` is the line that proves it.";
const READ_THE_BLANK: &str = "\
The Writer leaves this part for the user to write. The user wants to learn, so it must need a decision.

- Call tako's `answer_check` tool once, without `at`. Then end your turn.
- `right` is true when two good developers could write code here that behaves in different ways. It's false when anyone would type the same code.
- `why` says it in one short sentence.";
const CHECK_THE_PART: &str = "\
The user wrote this part. Read it in the file, and check their decision.

- Call tako's `answer_check` tool once. Then end your turn.
- `right` is true when what they decided works for this task. Judge what the code does, not its style.
- `why` is one short sentence. When it's right, say what the decision gives. When it isn't, name the one biggest gap, not the fix.
- `at` is the line that proves it.
- Don't change a file.";
const THE_WRITERS_VERSION: &str = "# The Writer's version\n\nThe user now sees it next to theirs. Theirs can be different and right. In `why`, say what matters between the two.";
const NO_ANSWER: &str = "The user said: I don't know. Leave `guess` empty.";

pub fn give_choices(question: &str) -> String {
    format!("{GIVE_CHOICES}\n\n# The question\n\n{question}")
}

pub fn judge(guess: &Guess, diffs: &[String], evidence: &[&Evidence]) -> String {
    let mut parts = vec![
        JUDGE.to_string(),
        format!("# The question\n\n{}", guess.question),
        format!("# The answer\n\n{}", answer(guess)),
    ];
    parts.extend(what_changed(diffs));
    parts.extend(what_was_found(evidence));
    parts.join("\n\n")
}

pub fn ask_why(diffs: &[String]) -> String {
    with_what_changed(ASK_WHY, diffs)
}

pub fn ask_reasons(diffs: &[String]) -> String {
    with_what_changed(ASK_REASONS, diffs)
}

fn with_what_changed(what_to_do: &str, diffs: &[String]) -> String {
    let mut parts = vec![what_to_do.to_string()];
    parts.extend(what_changed(diffs));
    parts.join("\n\n")
}

pub fn check(question: &str, sentence: &str, diffs: &[String]) -> String {
    let mut parts = vec![
        CHECK.to_string(),
        format!("# The question\n\n{question}"),
        format!("# The user's sentence\n\n{sentence}"),
    ];
    parts.extend(what_changed(diffs));
    parts.join("\n\n")
}

fn what_changed(diffs: &[String]) -> Option<String> {
    let files: Vec<String> = diffs.iter().map(|file| format!("`{file}`")).collect();
    (!files.is_empty()).then(|| {
        let files = files.join(" and ");
        format!("# What changed\n\nThe diff of this task is in {files}.")
    })
}

fn what_was_found(evidence: &[&Evidence]) -> Option<String> {
    let line = |one: &&Evidence| {
        let verdict = match one.verdict {
            EvidenceVerdict::Supports => "supports the idea",
            EvidenceVerdict::Against => "goes against the idea",
            EvidenceVerdict::Cause => "is the cause",
        };
        let idea = one
            .idea
            .as_ref()
            .map(|idea| format!(" Idea: {}", idea.text));
        let idea = idea.unwrap_or_default();
        format!("- This {verdict}: {} ({}){idea}", one.text, one.source)
    };
    let lines: Vec<String> = evidence.iter().map(line).collect();
    let list = lines.join("\n");
    (!lines.is_empty()).then(|| format!("# The evidence\n\n{list}"))
}

pub fn read_the_blank(blank: &Blank, diffs: &[String]) -> String {
    about_the_part(READ_THE_BLANK, blank, diffs)
}

pub fn check_the_part(blank: &Blank, diffs: &[String]) -> String {
    about_the_part(CHECK_THE_PART, blank, diffs)
}

pub fn write_it_yourself(blank: &Blank, why: &str) -> String {
    let part = named(blank);
    format!(
        "Write {part} yourself. The user gets no part in this task, because this one needs no decision: {why}\n\n{HAND_OVER_AGAIN}"
    )
}

pub fn write_the_users_part(blank: &Blank) -> String {
    let (part, decide) = (named(blank), &blank.decide);
    format!(
        "The user handed {part} back to you. Write it now. Decide this yourself, and say in one sentence why: {decide}\n\n{HAND_OVER_AGAIN}"
    )
}

fn named(blank: &Blank) -> String {
    let Blank {
        name,
        path,
        only_line,
        ..
    } = blank;
    let line = only_line.map_or(String::new(), |line| format!("line {line} of "));
    format!("{line}`{name}` in `{path}`")
}

fn about_the_part(what_to_do: &str, blank: &Blank, diffs: &[String]) -> String {
    let (part, decide) = (named(blank), &blank.decide);
    let mut parts = vec![
        what_to_do.to_string(),
        format!("# The part\n\n{part}"),
        format!("# What the user decides\n\n{decide}"),
    ];
    parts.extend(blank.versions.as_ref().map(|versions| {
        let writers = &versions.writers;
        format!("{THE_WRITERS_VERSION}\n\n```\n{writers}\n```")
    }));
    parts.extend(what_changed(diffs));
    parts.join("\n\n")
}

fn answer(guess: &Guess) -> String {
    let GuessState::Guessed { answer, confidence } = &guess.state else {
        return NO_ANSWER.to_string();
    };
    let sure = match confidence {
        Confidence::Guessing => "The user was guessing.",
        Confidence::FairlySure => "The user was fairly sure.",
        Confidence::Certain => "The user was certain.",
    };
    format!("{}\n\n{sure}", in_words(guess, answer))
}

pub fn in_words(guess: &Guess, answer: &GuessAnswer) -> String {
    match (answer, &guess.answer_with) {
        (GuessAnswer::Words { text }, _) => text.clone(),
        (GuessAnswer::Choice { choice }, AnswerWith::Choice { choices }) => {
            choices.get(*choice).cloned().unwrap_or_default()
        }
        (GuessAnswer::Choice { choice }, AnswerWith::YesOrNo) => YES_OR_NO
            .get(*choice)
            .map(ToString::to_string)
            .unwrap_or_default(),
        (GuessAnswer::Choice { .. }, _) => String::new(),
        (GuessAnswer::Files { files }, _) => {
            let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
            paths.join("\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guess(state: GuessState) -> Guess {
        let choices = ["In push()", "In pull()", "In both"].map(str::to_string);
        Guess {
            question: "Where will the retry go?".to_string(),
            answer_with: AnswerWith::Choice {
                choices: choices.to_vec(),
            },
            state,
            seconds: 3,
            arms_before: Vec::new(),
            found_by: None,
        }
    }

    #[test]
    fn the_coach_reads_your_answer_in_words() {
        let text = judge(
            &guess(GuessState::Guessed {
                answer: GuessAnswer::Choice { choice: 1 },
                confidence: Confidence::Certain,
            }),
            &["changes.diff".to_string()],
            &[],
        );
        assert!(
            text.contains("In pull()\n\nThe user was certain."),
            "{text}"
        );
        assert!(text.ends_with("The diff of this task is in `changes.diff`."));
    }

    #[test]
    fn a_gap_leaves_the_guess_empty() {
        let text = judge(&guess(GuessState::Gap), &[], &[]);
        assert!(text.contains(NO_ANSWER), "{text}");
    }
}
