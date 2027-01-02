use std::collections::BTreeSet;

use tako_protocol::mcp_server::{
    AgentDelivery, DeliveryState, McpServerList, McpServerRow, SignInState,
};
use tako_terminal::visible;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerState {
    Ready,
    LooksWhenItStarts,
    Needs(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerChoice {
    pub name: String,
    pub is_on: bool,
    pub state: ServerState,
}

const SIGN_IN_FIRST: &str = "sign in first";
const NEEDS_A_SECRET: &str = "needs its secret";
const NOT_IN_YOUR_LIST: &str = "not in your MCP servers";

pub fn choices(list: &McpServerList, on: &[String], agent: Option<&str>) -> Vec<ServerChoice> {
    let mut names = BTreeSet::new();
    let mut choices: Vec<ServerChoice> = list
        .servers
        .iter()
        .filter(|row| names.insert(row.name.as_str()))
        .map(|row| ServerChoice {
            name: row.name.clone(),
            is_on: on.contains(&row.name),
            state: state_of(row, agent),
        })
        .collect();
    let gone = on.iter().filter(|name| names.insert(name.as_str()));
    choices.extend(gone.map(|name| ServerChoice {
        name: name.clone(),
        is_on: true,
        state: ServerState::Needs(NOT_IN_YOUR_LIST.to_string()),
    }));
    choices
}

fn state_of(row: &McpServerRow, agent: Option<&str>) -> ServerState {
    let needs = |why: &str| ServerState::Needs(why.to_string());
    if let Some(error) = &row.error {
        return ServerState::Needs(visible(error));
    }
    if row.secrets.iter().any(|secret| !secret.set) {
        return needs(NEEDS_A_SECRET);
    }
    let is_its_agent = |of: &str| agent.is_none_or(|agent| agent == of);
    let mut sign_ins = row.sign_in.iter();
    if sign_ins.any(|one| is_its_agent(&one.agent) && one.state != SignInState::SignedIn) {
        return needs(SIGN_IN_FIRST);
    }
    let mut agents = row.agents.iter();
    match agents.find(|one| is_its_agent(&one.agent)) {
        Some(AgentDelivery {
            state: DeliveryState::LeftOut,
            reason: Some(reason),
            ..
        }) => ServerState::Needs(visible(reason)),
        Some(AgentDelivery {
            state: DeliveryState::Unchecked,
            ..
        }) => ServerState::LooksWhenItStarts,
        _ => ServerState::Ready,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn server(name: &str, changes: Value) -> Value {
        let mut server = json!({
            "name": name, "scope": "global", "file": "/Users/example/.tako/mcp.json",
            "transport": "http", "secrets": [], "sign_in": [], "error": null,
            "agents": [{"agent": "claude-code", "state": "sent", "reason": null}],
        });
        let changes = changes.as_object().unwrap().clone();
        server.as_object_mut().unwrap().extend(changes);
        server
    }

    fn states(servers: Vec<Value>, on: &[&str]) -> Vec<(String, bool, ServerState)> {
        let list = json!({"servers": servers, "found": [], "broken": []});
        let list: McpServerList = serde_json::from_value(list).unwrap();
        let on: Vec<String> = on.iter().map(|name| name.to_string()).collect();
        let choices = choices(&list, &on, Some("claude-code"));
        let choices = choices.into_iter();
        choices
            .map(|one| (one.name, one.is_on, one.state))
            .collect()
    }

    fn needs(why: &str) -> ServerState {
        ServerState::Needs(why.to_string())
    }

    #[test]
    fn each_server_says_what_it_still_needs() {
        let asked = json!({"sign_in": [{
            "sign_in": "1", "agent": "claude-code", "host": "mail.example.com",
            "state": "asked", "reason": null,
        }]});
        let agent = |state: &str, reason: Option<&str>| json!({"agents": [{"agent": "claude-code", "state": state, "reason": reason}]});
        let servers = vec![
            server("sentry", json!({})),
            server("gmail", asked),
            server(
                "tracker",
                json!({"secrets": [{"name": "key", "set": false}]}),
            ),
            server("files", agent("left_out", Some("Command `uvx` not found."))),
            server("docs", agent("unchecked", Some("Checked when it starts."))),
        ];
        let shown = states(servers, &["sentry", "linear"]);
        assert_eq!(
            shown,
            [
                ("sentry".to_string(), true, ServerState::Ready),
                ("gmail".to_string(), false, needs("sign in first")),
                ("tracker".to_string(), false, needs("needs its secret")),
                (
                    "files".to_string(),
                    false,
                    needs("Command `uvx` not found.")
                ),
                ("docs".to_string(), false, ServerState::LooksWhenItStarts),
                ("linear".to_string(), true, needs("not in your MCP servers")),
            ]
        );
    }

    #[test]
    fn what_another_agent_needs_doesnt_count() {
        let asked = json!({"sign_in": [{
            "sign_in": "1", "agent": "codex", "host": "mail.example.com",
            "state": "asked", "reason": null,
        }]});
        let shown = states(vec![server("gmail", asked)], &[]);
        assert_eq!(shown, [("gmail".to_string(), false, ServerState::Ready)]);
    }
}
