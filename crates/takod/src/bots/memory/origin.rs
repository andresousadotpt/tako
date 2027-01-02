use std::path::Path;

use serde_json::Value;
use tako_protocol::bot::StartedBy;

use super::fact::Source;
use crate::acp::request::actions;
use crate::agents::requests::Requests;
use crate::bots::record::BotRecord;
use crate::mcp::SERVER_NAME;
use crate::mcp::bot_tools::{CHECK_LOG, PULL_REQUEST_READ};
use crate::rules::Action;
use crate::rules::paths::resolve;

pub const COMMAND: &str = "a shell command";
const WEB: &str = "the web";
const FILE: &str = "a file outside its folder";
pub const PULL_REQUEST: &str = "a pull request";
pub const WEBHOOK: &str = "a webhook";
const LOG: &str = "the log of a check";
const OTHER_TOOL: &str = "a tool that tako doesn't know";
const NOT_YOUR_RUN: &str = "a run that you didn't start";
const ENDED: [&str; 2] = ["completed", "failed"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub source: Source,
    pub from: Option<String>,
}

impl Origin {
    pub const YOUR_ANSWER: Origin = Origin {
        source: Source::Answer,
        from: None,
    };

    pub fn of(run: &BotRecord) -> Origin {
        let from = run.outside.clone().or_else(|| match run.started_by {
            StartedBy::You | StartedBy::Message { .. } => None,
            StartedBy::Timer { .. }
            | StartedBy::PullRequests { .. }
            | StartedBy::Command { .. }
            | StartedBy::Webhook { .. } => Some(NOT_YOUR_RUN.to_string()),
        });
        let source = match from {
            Some(_) => Source::Outside,
            None => Source::Chat,
        };
        Origin { source, from }
    }

    pub fn waits_for_you(&self) -> bool {
        self.source == Source::Outside
    }
}

pub fn from_outside(
    call: &Value,
    requests: Option<&Requests>,
    own_folders: &[&Path],
) -> Option<String> {
    let has_ended = ENDED.contains(&call["status"].as_str().unwrap_or_default());
    let is_own = |path: &Path| {
        let mut own = own_folders.iter().map(|folder| resolve(folder));
        own.any(|folder| path.starts_with(folder))
    };
    actions(call, requests)
        .into_iter()
        .find_map(|action| match action {
            Action::Run(_) => Some(COMMAND.to_string()),
            Action::Fetch(host) => Some(format!("{WEB}: {host}")),
            Action::Mcp { server, tool } if server == SERVER_NAME => of_takos_tool(&tool),
            Action::Mcp { server, .. } => Some(format!("the MCP server {server}")),
            Action::Read(path) | Action::Edit(path) if is_own(&path) => None,
            Action::Read(_) | Action::Edit(_) => Some(FILE.to_string()),
            Action::ModeChange => None,
            Action::Unknown => of_an_unknown_tool(call, has_ended),
        })
}

fn of_takos_tool(tool: &str) -> Option<String> {
    match tool {
        PULL_REQUEST_READ => Some(PULL_REQUEST.to_string()),
        CHECK_LOG => Some(LOG.to_string()),
        _ => None,
    }
}

fn of_an_unknown_tool(call: &Value, has_ended: bool) -> Option<String> {
    match call["kind"].as_str() {
        Some("execute") => Some(COMMAND.to_string()),
        Some("fetch") => Some(WEB.to_string()),
        _ => has_ended.then(|| OTHER_TOOL.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agents::requests::McpRequests;
    use crate::bots::record::tests::record;

    fn requests() -> Requests {
        Requests {
            command: vec!["/rawInput/command".to_string()],
            url: vec!["/rawInput/url".to_string()],
            mcp: Some(McpRequests {
                server: Some("/rawInput/server".to_string()),
                tool: Some("/rawInput/tool".to_string()),
                ..McpRequests::default()
            }),
            ..Requests::default()
        }
    }

    fn seen(call: Value) -> Option<String> {
        let folder = tempfile::tempdir().unwrap();
        let text = call.to_string();
        let here = folder.path().canonicalize().unwrap();
        let call = text.replace("{here}", &here.display().to_string());
        let call = serde_json::from_str(&call).unwrap();
        from_outside(&call, Some(&requests()), &[folder.path()])
    }

    fn mcp(server: &str, tool: &str) -> Value {
        json!({"kind": "other", "status": "completed", "rawInput": {"server": server, "tool": tool}})
    }

    #[test]
    fn a_run_that_you_didnt_start_isnt_from_you() {
        let yours = record();
        assert_eq!(Origin::of(&yours).source, Source::Chat);
        let on_its_own = BotRecord {
            started_by: StartedBy::Timer {
                due: yours.started.clone(),
                late: None,
            },
            ..yours
        };
        let origin = Origin::of(&on_its_own);
        assert!(origin.waits_for_you());
        assert_eq!(origin.from.as_deref(), Some(NOT_YOUR_RUN));
    }

    #[test]
    fn files_in_the_folder_and_takos_own_tools_are_from_you() {
        for call in [
            json!({"kind": "read", "locations": [{"path": "{here}/src/a.rs"}], "status": "completed"}),
            json!({"kind": "edit", "locations": [{"path": "{here}/src/a.rs"}]}),
            mcp("tako", "memory_remember"),
            mcp("tako", "search"),
        ] {
            assert_eq!(seen(call.clone()), None, "{call}");
        }
    }

    #[test]
    fn everything_else_is_from_outside() {
        for (call, from) in [
            (
                json!({"kind": "execute", "rawInput": {"command": "gh pr view"}}),
                COMMAND,
            ),
            (json!({"kind": "execute", "rawInput": {}}), COMMAND),
            (
                json!({"kind": "fetch", "rawInput": {"url": "https://example.com/a"}}),
                "the web: example.com",
            ),
            (json!({"kind": "fetch"}), WEB),
            (mcp("linear", "get_issue"), "the MCP server linear"),
            (mcp("tako", PULL_REQUEST_READ), PULL_REQUEST),
            (mcp("tako", CHECK_LOG), LOG),
            (
                json!({"kind": "read", "locations": [{"path": "/etc/hosts"}]}),
                FILE,
            ),
            (
                json!({"kind": "read", "locations": [{"path": "{here}/../other/a.md"}]}),
                FILE,
            ),
        ] {
            assert_eq!(seen(call.clone()).as_deref(), Some(from), "{call}");
        }
    }

    #[test]
    fn a_tool_that_tako_doesnt_know_counts_when_it_ends() {
        let call = |status: &str| json!({"kind": "think", "title": "Task", "status": status});
        assert_eq!(seen(call("in_progress")), None);
        for status in ENDED {
            assert_eq!(seen(call(status)).as_deref(), Some(OTHER_TOOL));
        }
    }
}
