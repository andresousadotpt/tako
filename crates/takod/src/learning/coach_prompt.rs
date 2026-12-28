use tako_protocol::guess::{AnswerWith, Guess, GuessAnswer, GuessState};
use tako_protocol::task::Confidence;

pub const ASK: &str = "\
The user makes one guess about this task while the arms work. Write the question.

- Ask what the change will do or where it goes, like: Where will the retry go?
- Give 3 answers that a good developer could believe. Only one can turn out right.
- Never say which one you expect, not in the question and not in your handoff.
- Use only what you were given. Read a file only when you can't ask without it. The user waits.

Call tako's `question_ask` tool once. Then end your turn.";
const JUDGE: &str = "\
The arms are done. Put the user's guess next to what they did.

- Call tako's `guess_judge` tool once. Then end your turn.
- `guess` is the user's answer, cut into the parts you can check. Keep their words.
- `result` is what the arms did, in parts just as short. A part the user didn't expect has `surprise: true`.
- `why` says in one or two short sentences why the result matters. No praise, and no blame.
- Judge the idea, not the words.";
const NO_ANSWER: &str = "The user said: I don't know. Leave `guess` empty.";

pub fn judge(guess: &Guess, diffs: &[String]) -> String {
    let files: Vec<String> = diffs.iter().map(|file| format!("`{file}`")).collect();
    format!(
        "{JUDGE}\n\n# The question\n\n{}\n\n# The answer\n\n{}\n\n# What changed\n\nThe diff of this task is in {}.",
        guess.question,
        answer(guess),
        files.join(" and ")
    )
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
        );
        assert!(
            text.contains("In pull()\n\nThe user was certain."),
            "{text}"
        );
        assert!(text.ends_with("The diff of this task is in `changes.diff`."));
    }

    #[test]
    fn a_gap_leaves_the_guess_empty() {
        let text = judge(&guess(GuessState::Gap), &[]);
        assert!(text.contains(NO_ANSWER), "{text}");
    }
}
