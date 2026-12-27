use std::thread;

use futures::channel::oneshot;
use serde_json::{Value, json};

use super::script::CallTool;
use crate::http;

const MCP_VERSION: &str = "2025-11-25";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakoServer {
    url: String,
    authorization: String,
}

impl TakoServer {
    pub fn read(session_params: &Value) -> Option<TakoServer> {
        let server = &session_params["mcpServers"][0];
        Some(TakoServer {
            url: server["url"].as_str()?.to_string(),
            authorization: server["headers"][0]["value"].as_str()?.to_string(),
        })
    }

    pub async fn call(self, call: CallTool) -> Result<(), String> {
        let (done, reply) = oneshot::channel();
        thread::spawn(move || {
            let _ = done.send(self.call_now(&call));
        });
        reply
            .await
            .unwrap_or_else(|_| Err("the call ended early".to_string()))
    }

    fn call_now(&self, call: &CallTool) -> Result<(), String> {
        let body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": call.name, "arguments": call.arguments },
        });
        let headers = [
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
            ("MCP-Protocol-Version", MCP_VERSION),
            ("Authorization", self.authorization.as_str()),
        ];
        let reply = http::post(&self.url, &headers, &body.to_string());
        let reply = reply.map_err(|error| error.to_string())?;
        check(call, &reply.body)
    }
}

fn check(call: &CallTool, body: &str) -> Result<(), String> {
    let reply: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let said = reply["result"]["content"][0]["text"].as_str();
    let is_as_wanted = match &call.says {
        Some(wanted) => said.is_some_and(|said| said.contains(wanted.as_str())),
        None => said.is_some() && reply["result"]["isError"] != true,
    };
    is_as_wanted
        .then_some(())
        .ok_or_else(|| format!("{} answered {body}", call.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFUSED: &str =
        r#"{"result":{"content":[{"type":"text","text":"Say in why."}],"isError":true}}"#;
    const SAVED: &str = r#"{"result":{"content":[{"type":"text","text":"Saved."}]}}"#;

    fn call(says: Option<&str>) -> CallTool {
        CallTool {
            name: "result_set".to_string(),
            arguments: json!({ "passed": true }),
            says: says.map(str::to_string),
        }
    }

    #[test]
    fn an_error_fails_the_step_unless_the_script_names_it() {
        assert!(check(&call(None), SAVED).is_ok());
        assert!(check(&call(None), REFUSED).is_err());
        assert!(check(&call(Some("Say in why")), REFUSED).is_ok());
        assert!(check(&call(Some("Say in why")), SAVED).is_err());
    }

    #[test]
    fn the_server_comes_from_the_session_request() {
        let params = json!({ "mcpServers": [{
            "type": "http",
            "name": "tako",
            "url": "http://127.0.0.1:4000/mcp",
            "headers": [{ "name": "Authorization", "value": "Bearer sample" }],
        }] });

        let server = TakoServer::read(&params).unwrap();

        assert_eq!(server.url, "http://127.0.0.1:4000/mcp");
        assert_eq!(server.authorization, "Bearer sample");
        assert_eq!(TakoServer::read(&json!({ "mcpServers": [] })), None);
    }
}
