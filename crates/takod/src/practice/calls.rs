use serde_json::{Map, Value};

use crate::acp::request;
use crate::agents::requests::Requests;

const UPDATES: [&str; 2] = ["tool_call", "tool_call_update"];
const FAILED: &str = "failed";
const SHELL_FLAGS: [&str; 2] = [" -c", " -lc"];
const OUTPUT: [&str; 2] = ["rawOutput", "content"];

#[derive(Debug, Default)]
pub struct Calls(Vec<Map<String, Value>>);

pub fn calls_in(history: &[Value]) -> Calls {
    let mut calls: Vec<Map<String, Value>> = Vec::new();
    let updates = history.iter().filter_map(Value::as_object);
    let is_a_call = |update: &&Map<String, Value>| {
        let kind = update.get("sessionUpdate").and_then(Value::as_str);
        kind.is_some_and(|kind| UPDATES.contains(&kind))
    };
    for update in updates.filter(is_a_call) {
        let id = update.get("toolCallId");
        let known = calls.iter_mut().rev();
        match known.into_iter().find(|call| call.get("toolCallId") == id) {
            Some(call) => {
                let new = update.iter().filter(|(_, value)| !value.is_null());
                call.extend(new.map(|(key, value)| (key.clone(), value.clone())));
            }
            None => calls.push(update.clone()),
        }
    }
    Calls(calls)
}

impl Calls {
    pub fn output_of(&self, command: &str, requests: Option<&Requests>) -> Option<String> {
        let mut newest_first = self.0.iter().rev();
        let ran = newest_first.find(|call| {
            let line = request::command_line(&Value::Object((*call).clone()), requests);
            has_ended_well(call) && line.is_some_and(|line| ends_with(&line, command))
        })?;
        let mut texts = Vec::new();
        for key in OUTPUT {
            if let Some(value) = ran.get(key) {
                all_texts(value, &mut texts);
            }
        }
        Some(texts.join("\n"))
    }

    pub fn opened(&self, url: &str, requests: Option<&Requests>) -> bool {
        self.0
            .iter()
            .filter(|call| has_ended_well(call))
            .any(|call| {
                let opened = request::url(&Value::Object(call.clone()), requests);
                opened.is_some_and(|opened| without_the_place(&opened) == without_the_place(url))
            })
    }
}

fn has_ended_well(call: &Map<String, Value>) -> bool {
    call.get("status").and_then(Value::as_str) != Some(FAILED)
}

fn ends_with(line: &str, command: &str) -> bool {
    let line = line.trim().trim_end_matches(['\'', '"']);
    let Some(before) = line.strip_suffix(command.trim()) else {
        return false;
    };
    let before = before.trim_end();
    let starts_here = before.ends_with(['\'', '"', ';', '&', '|'])
        || SHELL_FLAGS.iter().any(|flag| before.ends_with(flag));
    before.is_empty() || starts_here
}

fn without_the_place(url: &str) -> &str {
    let page = url.split_once('#').map_or(url, |(page, _)| page);
    page.trim_end_matches('/')
}

fn all_texts<'a>(value: &'a Value, texts: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => texts.push(text),
        Value::Array(values) => values.iter().for_each(|value| all_texts(value, texts)),
        Value::Object(fields) => fields.values().for_each(|value| all_texts(value, texts)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn requests() -> Requests {
        Requests {
            command: vec!["/rawInput/command".to_string()],
            url: vec!["/rawInput/url".to_string()],
            ..Requests::default()
        }
    }

    fn ran(id: &str, command: Value, status: &str, output: &str) -> [Value; 2] {
        let input = json!({ "command": command });
        let result = json!({ "stdout": output });
        [
            json!({"sessionUpdate": "tool_call", "toolCallId": id, "rawInput": input}),
            json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "rawInput": null, "status": status, "rawOutput": result}),
        ]
    }

    fn output(history: &[Value], command: &str) -> Option<String> {
        calls_in(history).output_of(command, Some(&requests()))
    }

    #[test]
    fn a_command_counts_only_when_an_arm_ran_it_and_it_worked() {
        let words = json!(["bash", "-lc", "npm test"]);
        let mut history = ran("1", words, "completed", "4 passed").to_vec();
        assert_eq!(output(&history, "npm test").as_deref(), Some("4 passed"));
        assert_eq!(output(&history, "test"), None);
        assert_eq!(output(&history, "npm run lint"), None);
        history.extend(ran(
            "2",
            json!("cd api && npm test"),
            "completed",
            "5 passed",
        ));
        history.extend(ran("3", json!("npm test"), "failed", "1 failed"));
        assert_eq!(output(&history, "npm test").as_deref(), Some("5 passed"));
    }

    #[test]
    fn a_page_counts_only_when_an_arm_opened_it() {
        let input = json!({"url": "https://example.com/spec#keys"});
        let call = json!({"sessionUpdate": "tool_call", "toolCallId": "1", "rawInput": input});
        let calls = calls_in(&[call]);
        let opened = |url: &str| calls.opened(url, Some(&requests()));
        assert!(opened("https://example.com/spec#idempotency"));
        assert!(!opened("https://example.com/spec/v2"));
        assert!(!opened("https://example.com"));
    }
}
