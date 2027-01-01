use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::learner::Ability;
use tako_protocol::learning_session::ShownAt;

use super::item_add::opened_page;
use super::loop_tools::{NOT_YOURS, PRETEST_ASK, read, tool as tako_tool};
use super::proof::Proof;
use super::words::{Words, are_different};
use crate::daemon::Daemon;
use crate::learning::{self, CoachPart, place_in_no_telling_order};
use crate::learning_session::{self, AskedQuestion, FromTheCoach};
use crate::loops::record::TaskRun;

const CHOICES: usize = 3;
const FEWEST_QUESTIONS: usize = 2;
const MOST_QUESTIONS: usize = 3;
const MOST_CONCEPTS: usize = 3;
const LONGEST_TEXT: usize = 160;
const LONGEST_CHOICE: usize = 80;
const LONGEST_NAME: usize = 60;
const ABOUT: &str = "Ask the user 2 or 3 questions about the idea, before they learn it. The user sees only the questions and the choices, and the answers after the last one.";
const ASKED: &str = "The user sees your questions. End your turn.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    concepts: Vec<String>,
    look_for: String,
    questions: Vec<QuestionArgs>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuestionArgs {
    text: String,
    ability: Ability,
    choices: Vec<String>,
    right: usize,
    answer: String,
    path: Option<String>,
    line: Option<u32>,
    url: Option<String>,
}

pub fn list(daemon: &Daemon, arm: &ArmId) -> Option<Tool> {
    let (_, coach) = learning::coach_of(daemon, arm)?;
    (coach.part == CoachPart::AsksFirst).then(tool)
}

pub fn ask(daemon: &Daemon, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: Args = read(arguments, PRETEST_ASK)?;
    let (run, _) = learning::coach_of(daemon, arm).ok_or(NOT_YOURS)?;
    if !(FEWEST_QUESTIONS..=MOST_QUESTIONS).contains(&args.questions.len()) {
        return Err(format!(
            "Give {FEWEST_QUESTIONS} or {MOST_QUESTIONS} questions."
        ));
    }
    if !(1..=MOST_CONCEPTS).contains(&args.concepts.len()) {
        return Err(format!("Name 1 to {MOST_CONCEPTS} concepts."));
    }
    let words = Words::of(daemon);
    let concept = |name: &String| words.one_line("each concept", name, LONGEST_NAME);
    let concepts: Result<Vec<String>, String> = args.concepts.iter().map(concept).collect();
    let look_for = words.one_line("look_for", &args.look_for, LONGEST_TEXT)?;
    let asked = |own: QuestionArgs| checked(daemon, &run, &words, own);
    let questions: Result<Vec<AskedQuestion>, String> =
        args.questions.into_iter().map(asked).collect();
    let asks = FromTheCoach {
        questions: questions?,
        concepts: concepts?,
        look_for,
    };
    learning_session::is_asked(daemon, arm, asks)?;
    Ok(ASKED.to_string())
}

fn checked(
    daemon: &Daemon,
    run: &TaskRun,
    words: &Words,
    own: QuestionArgs,
) -> Result<AskedQuestion, String> {
    let text = words.one_line("each question's text", &own.text, LONGEST_TEXT)?;
    let answer = words.one_line("each answer", &own.answer, LONGEST_TEXT)?;
    let choice = |text: &String| words.one_line("each choice", text, LONGEST_CHOICE);
    let choices: Result<Vec<String>, String> = own.choices.iter().map(choice).collect();
    let (choices, right) = in_no_telling_order(choices?, own.right)?;
    Ok(AskedQuestion {
        text,
        ability: own.ability,
        choices,
        right,
        answer,
        at: source(daemon, run, words, own.path, own.line, own.url)?,
    })
}

fn in_no_telling_order(
    mut choices: Vec<String>,
    right: usize,
) -> Result<(Vec<String>, usize), String> {
    if choices.len() != CHOICES || !are_different(&choices) {
        return Err(format!("Give {CHOICES} choices that differ."));
    }
    let right = right.checked_sub(1).and_then(|at| choices.get(at)).cloned();
    let right = right.ok_or_else(|| format!("right is a number from 1 to {CHOICES}."))?;
    choices.sort_by_key(|text| place_in_no_telling_order(text));
    let at = choices.iter().position(|text| *text == right);
    Ok((choices, at.unwrap_or_default()))
}

fn source(
    daemon: &Daemon,
    run: &TaskRun,
    words: &Words,
    path: Option<String>,
    line: Option<u32>,
    url: Option<String>,
) -> Result<ShownAt, String> {
    match (path, line, url) {
        (Some(path), Some(line), None) => {
            let path = path.trim_start_matches("./").to_string();
            learning::line_of_code(daemon, run, path, line).map(ShownAt::Code)
        }
        (None, None, Some(url)) => {
            let url = opened_page(&Proof::of(daemon, run), words, &url)?;
            Ok(ShownAt::Page { url })
        }
        _ => Err("Each question needs path and line, or url.".to_string()),
    }
}

fn tool() -> Tool {
    let text = |longest: usize, about: &str| json!({ "type": "string", "maxLength": longest, "description": about });
    let choice = json!({ "type": "string", "maxLength": LONGEST_CHOICE });
    let question = json!({
        "type": "object",
        "properties": {
            "text": text(LONGEST_TEXT, "One question, like: A retry sends the same write again. What happens?"),
            "ability": { "type": "string", "enum": ["understanding", "reading", "debugging"], "description": "What the question needs: understanding how the parts work together, reading the code, or finding a cause" },
            "choices": { "type": "array", "items": choice, "minItems": CHOICES, "maxItems": CHOICES, "description": "3 short answers. Exactly one is right" },
            "right": { "type": "integer", "minimum": 1, "maximum": CHOICES, "description": "The number of the right choice" },
            "answer": text(LONGEST_TEXT, "What is right, in one short sentence. The user reads it after the last question"),
            "path": { "type": "string", "description": "For code: the file that shows the answer, as a path from the root of the repo" },
            "line": { "type": "integer", "minimum": 1, "description": "For code: the line that shows it, in the file as it is now" },
            "url": { "type": "string", "description": "For a page, in place of path and line: an https link that an arm opened in this task" }
        },
        "required": ["text", "ability", "choices", "right", "answer"]
    });
    let schema = json!({
        "type": "object",
        "properties": {
            "concepts": { "type": "array", "items": { "type": "string", "maxLength": LONGEST_NAME }, "minItems": 1, "maxItems": MOST_CONCEPTS, "description": "The names of the idea, in the words a developer would search for" },
            "look_for": text(LONGEST_TEXT, "What to watch for in the next step, like: who makes the key, and when"),
            "questions": { "type": "array", "items": question, "minItems": FEWEST_QUESTIONS, "maxItems": MOST_QUESTIONS }
        },
        "required": ["concepts", "look_for", "questions"]
    });
    tako_tool(PRETEST_ASK, ABOUT, schema)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three(texts: [&str; 3]) -> Vec<String> {
        texts.map(str::to_string).to_vec()
    }

    #[test]
    fn the_right_choice_stays_right_in_its_new_place() {
        for right in 1..=CHOICES {
            let choices = three(["Saved twice", "Saved once", "Never saved"]);
            let wanted = choices[right - 1].clone();
            let (sorted, at) = in_no_telling_order(choices, right).unwrap();
            assert_eq!(sorted[at], wanted);
        }
    }

    #[test]
    fn a_question_needs_three_choices_and_one_that_is_there() {
        let differ = || three(["Saved twice", "Saved once", "Never saved"]);
        assert!(in_no_telling_order(differ(), 0).is_err());
        assert!(in_no_telling_order(differ(), 4).is_err());
        assert!(in_no_telling_order(three(["Once", "once", "Never"]), 1).is_err());
        assert!(in_no_telling_order(differ()[..2].to_vec(), 1).is_err());
    }
}
