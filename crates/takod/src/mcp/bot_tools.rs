mod git_host;
mod loop_run;
mod memory;

use std::sync::Arc;

use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::bot::BotQuestion;
use tako_protocol::types::SessionId;

use super::loop_tools::{RESULT_SET, STEP_ADD};
use super::tools::{READ, SEARCH, schema_object};
use crate::bots;
use crate::bots::record::{self, Part, PullRequestText, Setup};
use crate::bots::run::ITS_LOOP_WORKS;
use crate::daemon::Daemon;

pub use loop_run::{LOOP_RUN, loop_run};
pub use memory::call as memory;

pub const DONE: &str = "done";
pub const ASK: &str = "ask";
pub use git_host::{CHECK_LOG, PULL_REQUEST_READ, check_log, pull_request_read};
pub const KEY_LINE_IN_ITS_LOOP: &str =
    "You work in a loop that a bot started. End your last message with your handoff.";
pub const KEY_LINE: &str = "You are a bot. Call tako's done tool with your report to end your run, or its ask tool when you need the user. Call memory_recall to search what you learned in earlier runs.";

pub const MEMORY_TOOLS: [&str; 6] = [
    memory::MEMORY_REMEMBER,
    memory::MEMORY_RECALL,
    memory::MEMORY_READ,
    memory::MEMORY_UPDATE,
    memory::MEMORY_FORGET,
    memory::MEMORY_LIST,
];
pub const BOT_TOOLS: [&str; 5] = [DONE, ASK, LOOP_RUN, PULL_REQUEST_READ, CHECK_LOG];

const DONE_ABOUT: &str = "End your run. Call it when your goal is met, or when nothing is left to do. The user reads your report later.";
const ASK_ABOUT: &str = "Ask the user one question, when you can't find something or the user must decide. Your run stops, and goes on with the answer. That can take days.";
const MOST_CHOICES: usize = 4;
const LONGEST_QUESTION: usize = 600;
const LONGEST_CHOICE: usize = 120;
const NO_REPORT: &str = "Write a report first: what you found, what you changed, and what is left.";
const LONGEST_TITLE: usize = 255;
const LONGEST_TEXT: usize = 60_000;
const NO_RUN: &str = "You have no run to end.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reach {
    pub library: bool,
    pub notes: bool,
}

impl Reach {
    pub const EVERYTHING: Reach = Reach {
        library: true,
        notes: true,
    };

    pub fn of(daemon: &Daemon, arm: &ArmId) -> Reach {
        caller(daemon, arm).map_or(Reach::EVERYTHING, |bot| Reach::of_a_bot(&bot.setup))
    }

    pub fn of_a_bot(setup: &Setup) -> Reach {
        Reach {
            library: setup.library,
            notes: setup.notes,
        }
    }

    pub fn has_something(self) -> bool {
        self.library || self.notes
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DoneArgs {
    report: String,
    pull_request: Option<PullRequestText>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AskArgs {
    question: String,
    #[serde(default)]
    choices: Vec<String>,
}

impl AskArgs {
    fn checked(self, known_values: &[String]) -> Result<BotQuestion, String> {
        let text = fits("question", &self.question, LONGEST_QUESTION)?;
        if self.choices.len() > MOST_CHOICES {
            return Err(format!("Give at most {MOST_CHOICES} choices."));
        }
        let choices = self.choices.iter();
        let choices: Result<Vec<&str>, String> = choices
            .map(|choice| fits("choice", choice, LONGEST_CHOICE))
            .collect();
        let safe = |text: &str| tako_redact::redact(text, known_values);
        Ok(BotQuestion {
            text: safe(text),
            choices: choices?.into_iter().map(safe).collect(),
        })
    }
}

pub fn fits<'a>(what: &str, text: &'a str, most: usize) -> Result<&'a str, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(format!("Your {what} is empty."));
    }
    if text.chars().count() > most {
        return Err(format!(
            "Your {what} is too long. Use at most {most} characters."
        ));
    }
    Ok(text)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub setup: Setup,
    pub part: Part,
}

pub fn caller(daemon: &Daemon, arm: &ArmId) -> Option<Caller> {
    let session = daemon.session_of(arm)?;
    let file = daemon.session_file(&session).ok()?;
    let part = record::part_of(&file, arm);
    let setup = file.bot?.setup;
    Some(Caller { setup, part })
}

pub fn may_call(Caller { setup, part }: &Caller, tool: &str) -> bool {
    match tool {
        DONE | ASK => *part == Part::TheBot,
        LOOP_RUN => *part == Part::TheBot && setup.loop_name.is_some(),
        STEP_ADD | RESULT_SET => *part == Part::InItsLoop,
        PULL_REQUEST_READ | CHECK_LOG => true,
        name if MEMORY_TOOLS.contains(&name) => *part == Part::TheBot,
        SEARCH | READ => Reach::of_a_bot(setup).has_something(),
        _ => false,
    }
}

pub fn own() -> Vec<Tool> {
    let mut tools = vec![
        done_tool(),
        ask_tool(),
        loop_run::tool(),
        git_host::pull_request_read_tool(),
        git_host::check_log_tool(),
    ];
    tools.extend(memory::tools());
    tools
}

fn ask_tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "question": { "type": "string", "maxLength": LONGEST_QUESTION, "description": "One question, with what the user must know to answer it" },
            "choices": { "type": "array", "maxItems": MOST_CHOICES, "items": { "type": "string", "maxLength": LONGEST_CHOICE }, "description": "Answers to pick from, if there are any. The user can also write another one" }
        },
        "required": ["question"]
    });
    Tool::new(ASK, ASK_ABOUT, schema_object(schema))
}

fn done_tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "report": { "type": "string", "description": "Short Markdown: what you found, what you changed, and what is left for the user" },
            "pull_request": {
                "type": "object",
                "description": "Only when your goal asks for a pull request. tako commits what you changed, pushes it, and opens a draft",
                "properties": {
                    "title": { "type": "string", "maxLength": LONGEST_TITLE, "description": "What the change does, on one line" },
                    "text": { "type": "string", "description": "Markdown for the reviewer: what changed, why, and how you checked it" }
                },
                "required": ["title", "text"]
            }
        },
        "required": ["report"]
    });
    Tool::new(DONE, DONE_ABOUT, schema_object(schema))
}

pub fn done(daemon: &Arc<Daemon>, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: DoneArgs = serde_json::from_value(arguments)
        .map_err(|error| format!("The done arguments are wrong: {error}."))?;
    let report = args.report.trim();
    if report.is_empty() {
        return Err(NO_REPORT.to_string());
    }
    let known_values = daemon.secret_values();
    let pull_request = args.pull_request.as_ref();
    let pull_request = pull_request
        .map(|text| checked(text, &known_values))
        .transpose()?;
    let session = run_to_end(daemon, arm)?;
    if pull_request.is_some() {
        git_host::worktree_of(daemon, arm)?;
    }
    let report = tako_redact::redact(report, &known_values);
    bots::run::reported(daemon, &session, report, pull_request);
    Ok("tako has your report. Stop now.".to_string())
}

fn checked(text: &PullRequestText, known_values: &[String]) -> Result<PullRequestText, String> {
    let title = fits("pull request's title", &text.title, LONGEST_TITLE)?;
    if title.contains('\n') {
        return Err("Write the pull request's title on one line.".to_string());
    }
    let text = fits("pull request's text", &text.text, LONGEST_TEXT)?;
    Ok(PullRequestText {
        title: tako_redact::redact(title, known_values),
        text: tako_redact::redact(text, known_values),
    })
}

pub fn ask(daemon: &Arc<Daemon>, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: AskArgs = serde_json::from_value(arguments)
        .map_err(|error| format!("The ask arguments are wrong: {error}."))?;
    let question = args.checked(&daemon.secret_values())?;
    let session = run_to_end(daemon, arm)?;
    bots::run::asked(daemon, &session, question);
    Ok("tako asks the user. Stop now.".to_string())
}

fn run_to_end(daemon: &Daemon, arm: &ArmId) -> Result<SessionId, String> {
    let session = own_run(daemon, arm)?;
    if daemon.bots().its_loop_works(&session) {
        return Err(ITS_LOOP_WORKS.to_string());
    }
    Ok(session)
}

fn own_run(daemon: &Daemon, arm: &ArmId) -> Result<SessionId, String> {
    let session = daemon.session_of(arm);
    session
        .filter(|session| daemon.is_a_bots(session))
        .ok_or_else(|| NO_RUN.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(library: bool, notes: bool) -> Setup {
        Setup {
            loop_name: None,
            permissions: Value::Null,
            mcp: Vec::new(),
            library,
            notes,
        }
    }

    fn bot(setup: Setup) -> Caller {
        Caller {
            setup,
            part: Part::TheBot,
        }
    }

    #[test]
    fn only_a_bot_with_a_loop_runs_it_and_its_arms_end_nothing() {
        let with_a_loop = Setup {
            loop_name: Some("feature".to_string()),
            ..setup(true, false)
        };
        let own = bot(with_a_loop.clone());
        let in_its_loop = Caller {
            setup: with_a_loop,
            part: Part::InItsLoop,
        };
        for tool in [DONE, ASK, LOOP_RUN].into_iter().chain(MEMORY_TOOLS) {
            assert!(may_call(&own, tool), "{tool}");
            assert!(!may_call(&in_its_loop, tool), "{tool}");
        }
        for tool in [STEP_ADD, RESULT_SET] {
            assert!(!may_call(&own, tool), "{tool}");
            assert!(may_call(&in_its_loop, tool), "{tool}");
        }
        assert!(may_call(&in_its_loop, SEARCH));
        assert!(!may_call(&bot(setup(true, true)), LOOP_RUN));
    }

    #[test]
    fn every_own_tool_is_on_the_list_of_tools_that_never_ask() {
        let names: Vec<String> = own().iter().map(|tool| tool.name.to_string()).collect();
        assert_eq!(names, [&BOT_TOOLS[..], &MEMORY_TOOLS[..]].concat());
    }

    #[test]
    fn a_bot_calls_only_its_own_tools() {
        let both = bot(setup(true, true));
        for tool in [DONE, ASK, SEARCH, READ, PULL_REQUEST_READ, CHECK_LOG] {
            assert!(may_call(&both, tool), "{tool}");
        }
        for tool in ["history", "learner_get", "item_add", "result_set"] {
            assert!(!may_call(&both, tool), "{tool}");
        }
    }

    fn question(question: &str, choices: usize) -> Result<BotQuestion, String> {
        let args = AskArgs {
            question: question.to_string(),
            choices: vec![" main ".to_string(); choices],
        };
        args.checked(&[])
    }

    #[test]
    fn a_question_has_words_and_at_most_four_choices() {
        let asked = question(" Which branch? ", 4).unwrap();
        assert_eq!(asked.text, "Which branch?");
        assert_eq!(asked.choices, ["main"; 4]);
        assert!(question("Which branch?", 5).is_err());
        assert!(question(" ", 0).is_err());
        assert!(question(&"a".repeat(LONGEST_QUESTION + 1), 0).is_err());
    }

    #[test]
    fn a_pull_request_has_a_title_on_one_line_and_a_text() {
        let text = |title: &str, text: &str| {
            let text = PullRequestText {
                title: title.to_string(),
                text: text.to_string(),
            };
            checked(&text, &["blue-door".to_string()])
        };
        let good = text(" Retry uploads ", "Tries blue-door three times.\n").unwrap();
        assert_eq!(good.title, "Retry uploads");
        assert_eq!(good.text, "Tries [REDACTED] three times.");
        assert!(text("Retry\nuploads", "Three times.").is_err());
        assert!(text("Retry uploads", " ").is_err());
        assert!(text(&"a".repeat(LONGEST_TITLE + 1), "Three times.").is_err());
    }

    #[test]
    fn a_bot_with_no_knowledge_cant_search() {
        let nothing = bot(setup(false, false));
        assert!(may_call(&nothing, DONE));
        assert!(!may_call(&nothing, SEARCH));
        assert!(may_call(&bot(setup(false, true)), READ));
        assert!(may_call(&bot(setup(true, false)), READ));
    }
}
