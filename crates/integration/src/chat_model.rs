use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use serde_json::{Value, json};

use crate::remote_mcp::{SeenRequest, TestServer, write_reply};

const CHAT_PATH: &str = "/v1";
const GEMINI_CALL: &str = "enerateContent";
const GEMINI_STREAM: &str = ":streamGenerateContent";
const GEMINI_VERSION: &str = "0.0.0";
const CALLS_START: &str = "<calls>";
const CALLS_END: &str = "</calls>";
pub const ARMS_FOLDER: &str = "{arms-folder}";

type Folder = Arc<OnceLock<PathBuf>>;

pub struct ChatModel {
    server: TestServer,
    arms_folder: Folder,
}

impl ChatModel {
    pub fn start() -> ChatModel {
        let arms_folder = Folder::default();
        let known = arms_folder.clone();
        let handler = move |request: &SeenRequest, connection: &mut TcpStream| {
            answer(request, connection, &known)
        };
        ChatModel {
            server: TestServer::serve(CHAT_PATH, Arc::new(handler)),
            arms_folder,
        }
    }

    pub fn arm_works_in(&self, folder: PathBuf) {
        self.arms_folder.set(folder).unwrap();
    }

    pub fn url(&self) -> &str {
        &self.server.url
    }

    pub fn address(&self) -> &str {
        self.url().trim_end_matches(CHAT_PATH)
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

fn answer(request: &SeenRequest, connection: &mut TcpStream, arms_folder: &OnceLock<PathBuf>) {
    let body: Value = serde_json::from_str(&request.body).unwrap_or_default();
    if request.path.contains(GEMINI_CALL) {
        answer_like_gemini(request, &body, next_call(&body, arms_folder), connection);
    } else {
        answer_like_openai(&body, next_call(&body, arms_folder), connection);
    }
}

fn next_call(body: &Value, arms_folder: &OnceLock<PathBuf>) -> Option<Value> {
    let call = calls_in(body).get(results_in(body).len())?.to_string();
    if !call.contains(ARMS_FOLDER) {
        return serde_json::from_str(&call).ok();
    }
    let folder = arms_folder.wait().to_str()?;
    serde_json::from_str(&call.replace(ARMS_FOLDER, folder)).ok()
}

fn answer_like_gemini(
    request: &SeenRequest,
    body: &Value,
    next_call: Option<Value>,
    connection: &mut TcpStream,
) {
    let has_tools = parts_of(body, "tools", "functionDeclarations")
        .next()
        .is_some();
    let part = match next_call {
        Some(call) if has_tools => {
            json!({ "functionCall": { "name": call["tool"], "args": call["input"] } })
        }
        _ if has_tools => json!({ "text": "Done." }),
        _ => json!({ "text": which_gemini_model().to_string() }),
    };
    let reply = json!({
        "candidates": [{
            "index": 0,
            "content": { "role": "model", "parts": [part] },
            "finishReason": "STOP",
        }],
        "usageMetadata": {
            "promptTokenCount": 1,
            "candidatesTokenCount": 1,
            "totalTokenCount": 2,
        },
        "modelVersion": GEMINI_VERSION,
    });
    if request.path.contains(GEMINI_STREAM) {
        let event = format!("data: {reply}\n\n");
        write_reply(connection, "text/event-stream", &[], &event);
    } else {
        write_reply(connection, "application/json", &[], &reply.to_string());
    }
}

fn which_gemini_model() -> Value {
    json!({
        "reasoning": "none",
        "model_choice": "flash",
        "complexity_reasoning": "none",
        "complexity_score": 1,
    })
}

fn parts_of<'a>(body: &'a Value, list: &str, inside: &'a str) -> impl Iterator<Item = &'a Value> {
    body[list]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(move |item| item[inside].as_array())
        .flatten()
}

fn answer_like_openai(body: &Value, next_call: Option<Value>, connection: &mut TcpStream) {
    let has_tools = body["tools"]
        .as_array()
        .is_some_and(|tools| !tools.is_empty());
    let done = results_in(body).len();
    let (delta, reason) = match next_call {
        Some(call) if has_tools => (tool_call(done, &call), "tool_calls"),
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
    let from_openai = messages_with(body, "tool")
        .into_iter()
        .map(|message| text_of(&message["content"]));
    let from_gemini = parts_of(body, "contents", "parts")
        .filter_map(|part| part.get("functionResponse"))
        .map(|answer| answer["response"].to_string());
    from_openai.chain(from_gemini).collect()
}

fn calls_in(body: &Value) -> Vec<Value> {
    let from_openai = messages_with(body, "user")
        .into_iter()
        .map(|message| text_of(&message["content"]));
    let from_gemini = parts_of(body, "contents", "parts")
        .filter_map(|part| part["text"].as_str())
        .map(str::to_string);
    from_openai
        .chain(from_gemini)
        .find_map(|text| {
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
