use std::sync::Arc;

use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;

use super::{fits, own_run};
use crate::bots;
use crate::daemon::Daemon;
use crate::mcp::tools::schema_object;

pub const LOOP_RUN: &str = "loop_run";

const ABOUT: &str = "Give one task to your loop. Its arms work in your folder, and tako sends you what they hand over. End your turn after this call.";
const LONGEST_TASK: usize = 8_000;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    task: String,
}

pub fn tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "task": { "type": "string", "maxLength": LONGEST_TASK, "description": "The whole task, with what you already know. The arms see only this" }
        },
        "required": ["task"]
    });
    Tool::new(LOOP_RUN, ABOUT, schema_object(schema))
}

pub async fn loop_run(
    daemon: &Arc<Daemon>,
    arm: &ArmId,
    arguments: Value,
) -> Result<String, String> {
    let args: Args = serde_json::from_value(arguments)
        .map_err(|error| format!("The loop_run arguments are wrong: {error}."))?;
    let task = fits("task", &args.task, LONGEST_TASK)?;
    let session = own_run(daemon, arm)?;
    let started = bots::run::run_its_loop(daemon, &session, task).await;
    let name = started.map_err(|error| error.message)?;
    Ok(format!(
        "The {name} loop works on it. End your turn now. tako sends you what its arms hand over."
    ))
}
