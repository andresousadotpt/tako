use std::sync::Arc;

use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::learning_session::Form;

use super::loop_tools::{BLANK_LEAVE, NOT_YOURS, part_of, read, tool as tako_tool};
use super::words::Words;
use crate::daemon::Daemon;
use crate::learning::{self, Left};

const LONGEST_NAME: usize = 80;
const LONGEST_DECISION: usize = 160;
const LONGEST_OWN: usize = 200;
const ABOUT: &str = "Leave one part of the code for the user to write. Call it once, after you wrote everything else and a stub that builds.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    file: String,
    line: u32,
    name: String,
    decide: String,
    #[serde(default)]
    own: Option<String>,
}

pub fn leave(daemon: &Arc<Daemon>, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: Args = read(arguments, BLANK_LEAVE)?;
    let (run, own) = part_of(daemon, arm)
        .filter(|(run, own)| learning::may_leave_a_part(daemon, run, own))
        .ok_or(NOT_YOURS)?;
    let words = Words::of(daemon);
    let left = Left {
        path: args.file.trim_start_matches("./").to_string(),
        line: args.line,
        name: words.one_line("name", &args.name, LONGEST_NAME)?,
        decide: words.one_line("decide", &args.decide, LONGEST_DECISION)?,
        own: args
            .own
            .map(|own| words.code("own", &own, LONGEST_OWN))
            .transpose()?,
    };
    learning::leave_a_part(daemon, &run, &own, left)?;
    Ok("The user writes this part. Don't write it. End your turn with your handoff.".to_string())
}

pub fn tool(form: Option<Form>) -> Tool {
    let mut schema = json!({
        "type": "object",
        "properties": {
            "file": { "type": "string", "description": "The file with the stub, as a path from the root of the repo" },
            "line": { "type": "integer", "minimum": 1, "description": "The line where the stub starts, with its name" },
            "name": { "type": "string", "maxLength": LONGEST_NAME, "description": "The function or test to write, like: giveUp(error, tries)" },
            "decide": { "type": "string", "maxLength": LONGEST_DECISION, "description": "What the user decides there, in one or two short sentences, like: When does the client stop trying? You decide. Never say what you would do" }
        },
        "required": ["file", "line", "name", "decide"]
    });
    if form == Some(Form::TryFirst) {
        schema["properties"]["own"] = json!({ "type": "string", "description": "Your own version of the part, as code, from the line with its name. The user sees it after they wrote theirs" });
        schema["required"] = json!(["file", "line", "name", "decide", "own"]);
    }
    tako_tool(BLANK_LEAVE, ABOUT, schema)
}
