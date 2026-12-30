use std::net::TcpStream;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::remote_mcp::{SeenRequest, TestServer, write_reply};

const CHAT_PATH: &str = "/v1";
const CALLS_START: &str = "<calls>";
const CALLS_END: &str = "</calls>";

pub struct ChatModel {
    server: TestServer,
}

impl ChatModel {
    pub fn start() -> ChatModel {
        ChatModel {
            server: TestServer::serve(CHAT_PATH, Arc::new(answer)),
        }
    }

    pub fn url(&self) -> &str {
        &self.server.url
    }

    pub fn tool_results(&self) -> Vec<String> {
        self.server
            .seen()
            .iter()
            .filter_map(|request| serde_json::from_str::<Value>(&request.body).ok())
            .map(|body| results_in(&body))
            .max_by_key(Vec::len)
            .unwrap_or_default()
    }
}

pub fn prompt_with(calls: &[(&str, Value)]) -> String {
    let calls: Vec<Value> = calls
        .iter()
        .map(|(tool, input)| json!({ "tool": tool, "input": input }))
        .collect();
    format!("{CALLS_START}{}{CALLS_END}", Value::from(calls))
}

fn answer(request: &SeenRequest, connection: &mut TcpStream) {
    let body: Value = serde_json::from_str(&request.body).unwrap_or_default();
    let has_tools = body["tools"]
        .as_array()
        .is_some_and(|tools| !tools.is_empty());
    let done = results_in(&body).len();
    let (delta, reason) = match calls_in(&body).get(done) {
        Some(call) if has_tools => (tool_call(done, call), "tool_calls"),
        _ => (json!({ "role": "assistant", "content": "Done." }), "stop"),
    };
    let events = [chunk(&delta, None), chunk(&json!({}), Some(reason))]
        .map(|event| format!("data: {event}\n\n"))
        .concat();
    write_reply(
        connection,
        "text/event-stream",
        &[],
        &format!("{events}data: [DONE]\n\n"),
    );
}

fn chunk(delta: &Value, finish_reason: Option<&str>) -> Value {
    json!({
        "id": "chat",
        "object": "chat.completion.chunk",
        "created": 1,
        "model": "fake",
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish_reason }],
    })
}

fn tool_call(index: usize, call: &Value) -> Value {
    json!({
        "role": "assistant",
        "tool_calls": [{
            "index": 0,
            "id": format!("call-{index}"),
            "type": "function",
            "function": { "name": call["tool"], "arguments": call["input"].to_string() },
        }],
    })
}

fn messages_with<'a>(body: &'a Value, role: &str) -> Vec<&'a Value> {
    body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|message| message["role"] == role)
        .collect()
}

fn results_in(body: &Value) -> Vec<String> {
    messages_with(body, "tool")
        .iter()
        .map(|message| text_of(&message["content"]))
        .collect()
}

fn calls_in(body: &Value) -> Vec<Value> {
    messages_with(body, "user")
        .iter()
        .find_map(|message| {
            let text = text_of(&message["content"]);
            let (_, after) = text.split_once(CALLS_START)?;
            let (calls, _) = after.split_once(CALLS_END)?;
            serde_json::from_str(calls).ok()
        })
        .unwrap_or_default()
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect(),
        _ => String::new(),
    }
}
