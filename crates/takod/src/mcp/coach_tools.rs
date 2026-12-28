use std::sync::Arc;

use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::learner::Ability;
use tako_protocol::task::{GuessPart, PinKind, ResultPart};

use super::loop_tools::{ANSWER_CHECK, GUESS_JUDGE, NOT_YOURS, QUESTION_ASK, read, tool};
use super::words::Words;
use crate::daemon::Daemon;
use crate::learning::{self, Checked, PinAt, ThenAsks, Verdict};

const CHOICES: usize = 3;
const MOST_PARTS: usize = 4;
const MOST_PINS: usize = 4;
const LONGEST_QUESTION: usize = 160;
const LONGEST_PART: usize = 80;
const LONGEST_WHY: usize = 240;
const ASK_ABOUT: &str = "Ask the user your one question about this task, with 3 answers to pick from. The user answers while the other arms work.";
const JUDGE_ABOUT: &str =
    "Say how the user's guess and the result go together. The user sees both next to each other.";
const CHECK_ABOUT: &str =
    "Say if the user's sentence names the reason why the change is safe. The user waits for it.";
const SAVED: &str = "Saved. End your turn.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AskArgs {
    text: String,
    #[serde(default)]
    choices: Vec<String>,
    ability: Ability,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckArgs {
    right: bool,
    why: String,
    at: Option<LineArgs>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LineArgs {
    path: String,
    line: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct JudgeArgs {
    guess: Vec<GuessPart>,
    result: Vec<ResultPart>,
    why: String,
    follow_up: Option<String>,
    #[serde(default)]
    pins: Vec<PinArgs>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PinArgs {
    kind: PinKind,
    path: String,
    line: u32,
}

pub fn list(daemon: &Daemon, arm: &ArmId) -> Vec<Tool> {
    if learning::coach_of(daemon, arm).is_none() {
        return Vec::new();
    }
    vec![ask_tool(), judge_tool(), check_tool()]
}

pub fn ask(daemon: &Daemon, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: AskArgs = read(arguments, QUESTION_ASK)?;
    let asks = learning::asks_for_choices(daemon, arm).ok_or(NOT_YOURS)?;
    let words = Words::of(daemon);
    let question = words.one_line("text", &args.text, LONGEST_QUESTION)?;
    let choices: Result<Vec<String>, String> = args
        .choices
        .iter()
        .map(|choice| words.one_line("each choice", choice, LONGEST_PART))
        .collect();
    let choices = choices?;
    if asks && !are_different(&choices) {
        return Err(format!("Give {CHOICES} choices that differ."));
    }
    learning::ask(daemon, arm, question, choices, args.ability)?;
    Ok("The user sees your question. End your turn.".to_string())
}

fn are_different(choices: &[String]) -> bool {
    let mut names: Vec<String> = choices.iter().map(|choice| choice.to_lowercase()).collect();
    names.sort_unstable();
    names.dedup();
    choices.len() == CHOICES && names.len() == CHOICES
}

pub async fn judge(daemon: &Arc<Daemon>, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: JudgeArgs = read(arguments, GUESS_JUDGE)?;
    learning::coach_of(daemon, arm).ok_or(NOT_YOURS)?;
    let words = Words::of(daemon);
    let verdict = checked(args, &words)?;
    match learning::judge(daemon, arm, verdict).await? {
        ThenAsks::Nothing => Ok(SAVED.to_string()),
        ThenAsks::WhyItsSafe => Ok(format!("Saved. One thing more.\n\n{}", learning::ASK_WHY)),
    }
}

pub fn check(daemon: &Arc<Daemon>, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: CheckArgs = read(arguments, ANSWER_CHECK)?;
    learning::coach_of(daemon, arm).ok_or(NOT_YOURS)?;
    let checked = Checked {
        is_right: args.right,
        why: Words::of(daemon).one_line("why", &args.why, LONGEST_QUESTION)?,
        at: args.at.map(|at| (at.path, at.line)),
    };
    learning::answered(daemon, arm, checked)?;
    Ok(SAVED.to_string())
}

fn checked(args: JudgeArgs, words: &Words) -> Result<Verdict, String> {
    if args.result.is_empty() {
        return Err("result needs at least one part.".to_string());
    }
    if args.guess.len().max(args.result.len()) > MOST_PARTS {
        return Err(format!("Give at most {MOST_PARTS} parts on each side."));
    }
    if args.pins.len() > MOST_PINS {
        return Err(format!("Give at most {MOST_PINS} pins."));
    }
    let guess = args.guess.into_iter().map(|part| {
        let text = words.one_line("each part of guess", &part.text, LONGEST_PART)?;
        Ok(GuessPart { text, ..part })
    });
    let result = args.result.into_iter().map(|part| {
        let text = words.one_line("each part of result", &part.text, LONGEST_PART)?;
        Ok(ResultPart { text, ..part })
    });
    let follow_up = args.follow_up.filter(|text| !text.trim().is_empty());
    let follow_up = follow_up.map(|text| words.one_line("follow_up", &text, LONGEST_QUESTION));
    let pins = args.pins.into_iter().map(|pin| PinAt {
        kind: pin.kind,
        path: pin.path,
        line: pin.line,
    });
    Ok(Verdict {
        guess: guess.collect::<Result<_, String>>()?,
        result: result.collect::<Result<_, String>>()?,
        why: words.one_line("why", &args.why, LONGEST_WHY)?,
        follow_up: follow_up.transpose()?,
        pins: pins.collect(),
    })
}

fn ask_tool() -> Tool {
    let choice = json!({ "type": "string", "maxLength": LONGEST_PART });
    let schema = json!({
        "type": "object",
        "properties": {
            "text": { "type": "string", "maxLength": LONGEST_QUESTION, "description": "The question in one line, like: Where will the retry go?" },
            "choices": { "type": "array", "items": choice, "minItems": CHOICES, "maxItems": CHOICES, "description": "3 short answers that could all be true. Only one turns out right. Leave it out when you ask why a change is safe" },
            "ability": { "type": "string", "enum": ["understanding", "reading", "debugging"], "description": "What the question needs: understanding how the parts work together, reading the code, or finding a cause" }
        },
        "required": ["text", "ability"]
    });
    tool(QUESTION_ASK, ASK_ABOUT, schema)
}

fn check_tool() -> Tool {
    let at = json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "A path from the root of the repo" },
            "line": { "type": "integer", "minimum": 1, "description": "The line in the file as it is now" }
        },
        "required": ["path", "line"],
        "description": "The line that proves it"
    });
    let schema = json!({
        "type": "object",
        "properties": {
            "right": { "type": "boolean", "description": "True when the sentence names the real reason" },
            "why": { "type": "string", "maxLength": LONGEST_QUESTION, "description": "When it's right: what makes the change safe. When it isn't: the one biggest gap. One short sentence" },
            "at": at
        },
        "required": ["right", "why"]
    });
    tool(ANSWER_CHECK, CHECK_ABOUT, schema)
}

fn judge_tool() -> Tool {
    let text = json!({ "type": "string", "maxLength": LONGEST_PART });
    let part = |mark: &str| {
        json!({
            "type": "object",
            "properties": { "text": text, mark: { "type": "boolean" } },
            "required": ["text", mark]
        })
    };
    let pin = json!({
        "type": "object",
        "properties": {
            "kind": { "type": "string", "enum": ["guess", "surprise"] },
            "path": { "type": "string", "description": "A changed file, as a path from the root of the repo" },
            "line": { "type": "integer", "minimum": 1, "description": "The line in the file as it is now" }
        },
        "required": ["kind", "path", "line"]
    });
    let schema = json!({
        "type": "object",
        "properties": {
            "guess": { "type": "array", "items": part("right"), "maxItems": MOST_PARTS, "description": "The user's answer in parts. Empty when they had no guess" },
            "result": { "type": "array", "items": part("surprise"), "minItems": 1, "maxItems": MOST_PARTS, "description": "What the arms did, in parts" },
            "why": { "type": "string", "maxLength": LONGEST_WHY, "description": "Why the result matters, in one or two short sentences" },
            "follow_up": { "type": "string", "maxLength": LONGEST_QUESTION, "description": "One question to practice later. Leave it out when nothing was a surprise" },
            "pins": { "type": "array", "items": pin, "maxItems": MOST_PINS, "description": "The lines that show it" }
        },
        "required": ["guess", "result", "why"]
    });
    tool(GUESS_JUDGE, JUDGE_ABOUT, schema)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(arguments: Value) -> Result<Verdict, String> {
        let words = Words {
            secrets: Arc::from([]),
        };
        checked(read(arguments, GUESS_JUDGE)?, &words)
    }

    #[test]
    fn a_verdict_has_short_parts_and_a_result() {
        let part = |text: &str| json!([{ "text": text, "surprise": false }]);
        let of = |result: Value| json!({ "guess": [], "result": result, "why": "It waits." });
        assert!(verdict(of(part("In push()"))).is_ok());
        assert!(verdict(of(json!([]))).is_err());
        assert!(verdict(of(part("  "))).is_err());
        assert!(verdict(of(part(&"long ".repeat(30)))).is_err());
    }

    #[test]
    fn a_question_needs_three_choices_that_differ() {
        let differ = |choices: &[&str]| {
            let choices: Vec<String> = choices.iter().map(ToString::to_string).collect();
            are_different(&choices)
        };
        assert!(differ(&["In push()", "In pull()", "In both"]));
        assert!(!differ(&["In push()", "in push()", "In both"]));
        assert!(!differ(&["In push()", "In pull()"]));
    }
}
