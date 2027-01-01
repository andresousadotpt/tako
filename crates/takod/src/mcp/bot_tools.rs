use std::sync::Arc;

use rmcp::model::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use tako_protocol::arm::ArmId;

use super::tools::{READ, SEARCH, schema_object};
use crate::bots;
use crate::bots::record::Setup;
use crate::daemon::Daemon;

pub const DONE: &str = "done";
pub const KEY_LINE: &str = "You are a bot. Call tako's done tool with your report to end your run.";

const DONE_ABOUT: &str = "End your run. Call it when your goal is met, or when nothing is left to do. The user reads your report later.";
const NO_REPORT: &str = "Write a report first: what you found, what you changed, and what is left.";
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
        setup_of(daemon, arm).map_or(Reach::EVERYTHING, |setup| Reach::of_a_bot(&setup))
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
}

pub fn setup_of(daemon: &Daemon, arm: &ArmId) -> Option<Setup> {
    let session = daemon.session_of(arm)?;
    let record = daemon.session_file(&session).ok()?.bot?;
    Some(record.setup)
}

pub fn may_call(setup: &Setup, tool: &str) -> bool {
    match tool {
        DONE => true,
        SEARCH | READ => Reach::of_a_bot(setup).has_something(),
        _ => false,
    }
}

pub fn done_tool() -> Tool {
    let schema = json!({
        "type": "object",
        "properties": {
            "report": { "type": "string", "description": "Short Markdown: what you found, what you changed, and what is left for the user" }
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
    let is_bots = |session: &_| daemon.is_a_bots(session);
    let session = daemon.session_of(arm).filter(is_bots).ok_or(NO_RUN)?;
    let report = tako_redact::redact(report, &daemon.secret_values());
    bots::run::reported(daemon, &session, report);
    Ok("tako has your report. Stop now.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(library: bool, notes: bool) -> Setup {
        Setup {
            permissions: Value::Null,
            mcp: Vec::new(),
            library,
            notes,
        }
    }

    #[test]
    fn a_bot_calls_only_its_own_tools() {
        let both = setup(true, true);
        for tool in [DONE, SEARCH, READ] {
            assert!(may_call(&both, tool), "{tool}");
        }
        for tool in ["history", "learner_get", "item_add", "result_set"] {
            assert!(!may_call(&both, tool), "{tool}");
        }
    }

    #[test]
    fn a_bot_with_no_knowledge_cant_search() {
        let nothing = setup(false, false);
        assert!(may_call(&nothing, DONE));
        assert!(!may_call(&nothing, SEARCH));
        assert!(may_call(&setup(false, true), READ));
        assert!(may_call(&setup(true, false), READ));
    }
}
