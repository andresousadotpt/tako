use std::path::Path;

use serde_json::Value;
use url::Url;

use crate::agents::requests::{McpRequests, Requests, SERVER_SLOT, TOOL_SLOT};
use crate::rules::Action;
use crate::rules::{paths, shell};

const KIND: &str = "/kind";
const TITLE: &str = "/title";
const EXECUTE: &str = "execute";
const LOCATIONS: &str = "/locations";
const SWITCH_MODE: &str = "switch_mode";
const EDIT_KINDS: [&str; 3] = ["edit", "delete", "move"];
pub const READ_KINDS: [&str; 2] = ["read", "search"];
const SCHEME_GAP: &str = "://";
const DEFAULT_SCHEME: &str = "https://";

pub fn actions(tool_call: &Value, requests: Option<&Requests>) -> Vec<Action> {
    if kind_of(tool_call) == SWITCH_MODE {
        return vec![Action::ModeChange];
    }
    let requests = requests.cloned().unwrap_or_default();
    let mut found = fetches(tool_call, &requests);
    if found.is_empty() {
        found.extend(command(tool_call, &requests));
    }
    found.extend(mcp_tool(tool_call, requests.mcp.as_ref()));
    found.extend(location_actions(tool_call));
    if found.is_empty() {
        found.push(Action::Unknown);
    }
    found
}

fn kind_of(tool_call: &Value) -> &str {
    tool_call
        .pointer(KIND)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn first_value<'a>(tool_call: &'a Value, pointers: &[String]) -> Option<&'a Value> {
    pointers
        .iter()
        .filter_map(|pointer| tool_call.pointer(pointer))
        .find(|value| value.is_string() || value.is_array())
}

fn fetches(tool_call: &Value, requests: &Requests) -> Vec<Action> {
    let from_url = first_value(tool_call, &requests.url)
        .and_then(Value::as_str)
        .and_then(host_of_url);
    let from_host = first_value(tool_call, &requests.host)
        .and_then(Value::as_str)
        .map(clean_host);
    from_url
        .into_iter()
        .chain(from_host)
        .map(Action::Fetch)
        .collect()
}

fn host_of_url(text: &str) -> Option<String> {
    let full = if text.contains(SCHEME_GAP) {
        text.to_string()
    } else {
        format!("{DEFAULT_SCHEME}{text}")
    };
    let url = Url::parse(&full).ok()?;
    url.host_str().map(clean_host)
}

fn clean_host(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}

fn command(tool_call: &Value, requests: &Requests) -> Option<Action> {
    command_line(tool_call, Some(requests)).map(Action::Run)
}

pub fn command_line(tool_call: &Value, requests: Option<&Requests>) -> Option<String> {
    let requests = requests?;
    if requests.title_is_command && kind_of(tool_call) == EXECUTE {
        return tool_call
            .pointer(TITLE)
            .and_then(Value::as_str)
            .map(str::to_string);
    }
    match first_value(tool_call, &requests.command)? {
        Value::String(line) => Some(line.clone()),
        Value::Array(words) => {
            let words: Option<Vec<&str>> = words.iter().map(Value::as_str).collect();
            Some(shell::join(&words?))
        }
        _ => None,
    }
}

pub fn url(tool_call: &Value, requests: Option<&Requests>) -> Option<String> {
    let url = first_value(tool_call, &requests?.url)?;
    url.as_str().map(str::to_string)
}

fn mcp_tool(tool_call: &Value, mcp: Option<&McpRequests>) -> Option<Action> {
    let mcp = mcp?;
    let text_at = |pointer: &Option<String>| {
        pointer
            .as_deref()
            .and_then(|pointer| tool_call.pointer(pointer))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let server = text_at(&mcp.server);
    if let (Some(server), Some(tool)) = (&server, text_at(&mcp.tool)) {
        return Some(Action::Mcp {
            server: server.clone(),
            tool,
        });
    }
    let name = text_at(&mcp.name)?;
    let (server, tool) = take_apart(&name, mcp.pattern.as_deref()?, server.as_deref())?;
    Some(Action::Mcp { server, tool })
}

fn take_apart(name: &str, pattern: &str, server: Option<&str>) -> Option<(String, String)> {
    let (before_tool, after_tool) = pattern.split_once(TOOL_SLOT)?;
    let middle = name.strip_suffix(after_tool)?;
    match before_tool.split_once(SERVER_SLOT) {
        Some((prefix, gap)) => {
            let rest = middle.strip_prefix(prefix)?;
            let (found_server, tool) = match server {
                Some(server) => (server, rest.strip_prefix(server)?.strip_prefix(gap)?),
                None => rest.split_once(gap).filter(|_| !gap.is_empty())?,
            };
            Some((found_server.to_string(), tool.to_string()))
        }
        None => {
            let tool = middle.strip_prefix(before_tool)?;
            Some((server?.to_string(), tool.to_string()))
        }
    }
    .filter(|(server, tool)| !server.is_empty() && !tool.is_empty())
}

fn location_actions(tool_call: &Value) -> Vec<Action> {
    let kind = kind_of(tool_call);
    let make: fn(std::path::PathBuf) -> Action = if EDIT_KINDS.contains(&kind) {
        Action::Edit
    } else if READ_KINDS.contains(&kind) {
        Action::Read
    } else {
        return Vec::new();
    };
    let Some(locations) = tool_call.pointer(LOCATIONS).and_then(Value::as_array) else {
        return Vec::new();
    };
    locations
        .iter()
        .map(
            |location| match location.get("path").and_then(Value::as_str) {
                Some(path) if Path::new(path).is_absolute() => {
                    make(paths::resolve(Path::new(path)))
                }
                _ => Action::Unknown,
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;

    fn claude_code() -> Requests {
        Requests {
            command: vec!["/rawInput/command".to_string()],
            title_is_command: false,
            url: vec!["/rawInput/url".to_string()],
            host: vec!["/rawInput/host".to_string()],
            mcp: Some(McpRequests {
                server: Some("/_meta/claudeCode/mcpServer/name".to_string()),
                tool: None,
                name: Some("/_meta/claudeCode/toolName".to_string()),
                pattern: Some("mcp__{srv}__{tool}".to_string()),
            }),
        }
    }

    fn codex() -> Requests {
        Requests {
            command: vec!["/rawInput/command".to_string()],
            title_is_command: false,
            url: vec!["/rawInput/url".to_string()],
            host: Vec::new(),
            mcp: Some(McpRequests {
                server: Some("/rawInput/server".to_string()),
                tool: Some("/rawInput/tool".to_string()),
                name: None,
                pattern: None,
            }),
        }
    }

    #[test]
    fn reads_a_command_from_the_title_only_when_it_runs_one() {
        let gemini = Requests {
            title_is_command: true,
            ..Requests::default()
        };
        let run = json!({"toolCallId": "t", "kind": "execute", "title": "echo a && touch b"});
        assert_eq!(
            actions(&run, Some(&gemini)),
            [Action::Run("echo a && touch b".to_string())]
        );
        let other = json!({"toolCallId": "t", "kind": "other", "title": "say_hi"});
        assert_eq!(actions(&other, Some(&gemini)), [Action::Unknown]);
    }

    #[test]
    fn reads_a_claude_code_command() {
        let tool_call = json!({"toolCallId": "t", "kind": "execute", "title": "`npm test`", "rawInput": {"command": "npm test", "description": "Run tests"}});
        assert_eq!(
            actions(&tool_call, Some(&claude_code())),
            [Action::Run("npm test".to_string())]
        );
    }

    #[test]
    fn reads_a_codex_command_given_as_words() {
        let tool_call = json!({"toolCallId": "t", "kind": "execute", "rawInput": {"command": ["bash", "-lc", "npm test && git push"], "cwd": "/work"}});
        assert_eq!(
            actions(&tool_call, Some(&codex())),
            [Action::Run("bash -lc 'npm test && git push'".to_string())]
        );
    }

    #[test]
    fn a_url_or_host_is_a_fetch_and_beats_the_command() {
        let fetch = json!({"kind": "fetch", "rawInput": {"url": "https://Docs.Example.com/a?b"}});
        assert_eq!(
            actions(&fetch, Some(&claude_code())),
            [Action::Fetch("docs.example.com".to_string())]
        );
        let network = json!({"kind": "execute", "rawInput": {"host": "registry.npmjs.org", "command": "npm install"}});
        assert_eq!(
            actions(&network, Some(&claude_code())),
            [Action::Fetch("registry.npmjs.org".to_string())]
        );
    }

    #[test]
    fn reads_a_claude_code_mcp_tool_from_meta() {
        let tool_call = json!({"kind": "other", "rawInput": {"team": "x"}, "_meta": {"claudeCode": {"toolName": "mcp__linear__list_issues", "mcpServer": {"name": "linear"}}}});
        assert_eq!(
            actions(&tool_call, Some(&claude_code())),
            [Action::Mcp {
                server: "linear".to_string(),
                tool: "list_issues".to_string()
            }]
        );
    }

    #[test]
    fn a_pattern_alone_takes_a_name_apart() {
        assert_eq!(
            take_apart("mcp__linear__list_issues", "mcp__{srv}__{tool}", None),
            Some(("linear".to_string(), "list_issues".to_string()))
        );
        assert_eq!(take_apart("Bash", "mcp__{srv}__{tool}", None), None);
    }

    #[test]
    fn an_mcp_tool_with_a_url_is_both_a_fetch_and_a_tool() {
        let tool_call = json!({"kind": "fetch", "rawInput": {"server": "browser", "tool": "open", "url": "https://example.com"}});
        assert_eq!(
            actions(&tool_call, Some(&codex())),
            [
                Action::Fetch("example.com".to_string()),
                Action::Mcp {
                    server: "browser".to_string(),
                    tool: "open".to_string()
                }
            ]
        );
    }

    #[test]
    fn reads_a_codex_mcp_tool() {
        let tool_call =
            json!({"kind": "other", "rawInput": {"server": "github", "tool": "create_issue"}});
        assert_eq!(
            actions(&tool_call, Some(&codex())),
            [Action::Mcp {
                server: "github".to_string(),
                tool: "create_issue".to_string()
            }]
        );
    }

    #[test]
    fn edits_and_reads_come_from_acp_locations() {
        let edit = json!({"kind": "edit", "locations": [{"path": "/no/such/a.rs"}, {"path": "/no/such/b.rs"}]});
        assert_eq!(
            actions(&edit, None),
            [
                Action::Edit(PathBuf::from("/no/such/a.rs")),
                Action::Edit(PathBuf::from("/no/such/b.rs"))
            ]
        );
        let search = json!({"kind": "search", "locations": [{"path": "/no/such"}]});
        assert_eq!(
            actions(&search, None),
            [Action::Read(PathBuf::from("/no/such"))]
        );
    }

    #[test]
    fn a_relative_location_is_unknown() {
        let edit = json!({"kind": "edit", "locations": [{"path": "src/a.rs"}]});
        assert_eq!(actions(&edit, None), [Action::Unknown]);
    }

    #[test]
    fn a_mode_change_is_never_read_as_anything_else() {
        let switch = json!({"kind": "switch_mode", "rawInput": {"command": "npm test"}});
        assert_eq!(actions(&switch, Some(&claude_code())), [Action::ModeChange]);
    }

    #[test]
    fn with_no_requests_a_command_is_unknown() {
        let tool_call = json!({"kind": "execute", "rawInput": {"command": "npm test"}});
        assert_eq!(actions(&tool_call, None), [Action::Unknown]);
    }
}
