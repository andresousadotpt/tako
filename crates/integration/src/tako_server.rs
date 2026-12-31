use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use tako_testkit::http::{self, HttpReply};

pub const MCP_VERSION: &str = "2025-11-25";

pub struct TakoServer {
    pub url: String,
    pub token: String,
    pub system_prompt: Value,
}

pub fn params_sent(log: &Path, wanted: &str) -> Value {
    fs::read_to_string(log)
        .unwrap()
        .lines()
        .rev()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|request| request["method"] == wanted)
        .unwrap_or_else(|| panic!("the fake agent got no {wanted}"))["params"]
        .clone()
}

pub fn mcp_call(url: &str, headers: &[(&str, &str)], method: &str, params: Value) -> HttpReply {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let mut all = vec![
        ("Content-Type", "application/json"),
        ("Accept", "application/json, text/event-stream"),
        ("MCP-Protocol-Version", MCP_VERSION),
    ];
    all.extend_from_slice(headers);
    http::post(url, &all, &body.to_string()).unwrap()
}

pub fn text_of(reply: &HttpReply) -> String {
    assert_eq!(reply.status, 200, "{}", reply.body);
    let result: Value = serde_json::from_str(&reply.body).unwrap();
    result["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string()
}

impl TakoServer {
    pub fn sent_to_the_agent(log: &Path, method: &str) -> TakoServer {
        let params = params_sent(log, method);
        let entry = &params["mcpServers"][0];
        assert_eq!(entry["type"], "http");
        assert_eq!(entry["name"], "tako");
        assert_eq!(entry["headers"][0]["name"], "Authorization");
        let bearer = entry["headers"][0]["value"].as_str().unwrap();
        TakoServer {
            url: entry["url"].as_str().unwrap().to_string(),
            token: bearer.strip_prefix("Bearer ").unwrap().to_string(),
            system_prompt: params["systemPrompt"].clone(),
        }
    }

    pub fn call(&self, tool: &str, arguments: &Value) -> HttpReply {
        let bearer = format!("Bearer {}", self.token);
        let params = json!({ "name": tool, "arguments": arguments });
        let headers = [("Authorization", bearer.as_str())];
        mcp_call(&self.url, &headers, "tools/call", params)
    }

    pub fn search(&self, query: &str) -> HttpReply {
        self.call("search", &json!({ "query": query }))
    }

    pub fn read(&self, path: &Path) -> HttpReply {
        self.call("read", &json!({ "path": path }))
    }
}
