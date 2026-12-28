use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;
use tako_protocol::evidence::EvidenceVerdict;

use super::loop_tools::{EVIDENCE_ADD, NOT_YOURS, part_of, read, tool as tako_tool};
use super::words::Words;
use crate::daemon::Daemon;
use crate::learning::{self, Found};

const MOST_OF_AN_ARM: usize = 6;
const LONGEST_TEXT: usize = 200;
const LONGEST_CODE: usize = 160;
const LONGEST_SOURCE: usize = 160;
const ABOUT: &str = "Show the user one thing that you found about the cause of the bug, with the place that proves it. Call it once for each thing, as soon as you find it.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    verdict: EvidenceVerdict,
    text: String,
    code: Option<String>,
    source: String,
}

pub fn add(daemon: &Daemon, arm: &ArmId, arguments: Value) -> Result<String, String> {
    let args: Args = read(arguments, EVIDENCE_ADD)?;
    let (run, own) = part_of(daemon, arm)
        .filter(|(run, own)| learning::adds_evidence(run, own))
        .ok_or(NOT_YOURS)?;
    let words = Words::of(daemon);
    let code = args.code.filter(|code| !code.trim().is_empty());
    let code = code.map(|code| words.one_line("code", &code, LONGEST_CODE));
    let found = Found {
        verdict: args.verdict,
        text: words.one_line("text", &args.text, LONGEST_TEXT)?,
        code: code.transpose()?,
        source: words.one_line("source", &args.source, LONGEST_SOURCE)?,
    };
    learning::add_evidence(daemon, &run, &own, found, MOST_OF_AN_ARM)
        .map_err(|error| error.message)?;
    Ok("Saved. The user sees it.".to_string())
}

pub fn tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "verdict": { "type": "string", "enum": ["supports", "against", "cause"], "description": "supports: it fits the idea you test. against: it can't be true together with the idea. cause: a test or a value proves that this is the cause" },
            "text": { "type": "string", "maxLength": LONGEST_TEXT, "description": "What you found, in one or two short sentences" },
            "code": { "type": "string", "maxLength": LONGEST_CODE, "description": "The one line of code or output that shows it" },
            "source": { "type": "string", "maxLength": LONGEST_SOURCE, "description": "Where it is, like: src/cache/key.ts:12. For output, the command or the log" }
        },
        "required": ["verdict", "text", "source"]
    });
    tako_tool(EVIDENCE_ADD, ABOUT, schema)
}
