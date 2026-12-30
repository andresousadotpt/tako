use serde_json::{Map, Value};

use crate::acp::request::{self, READ_KINDS};
use crate::agents::requests::Requests;

pub const UPDATES: [&str; 2] = ["tool_call", "tool_call_update"];
const IN_PROGRESS: &str = "in_progress";
const COMPLETED: &str = "completed";
const FAILED: &str = "failed";
const ABORTED: &str = "[Command was aborted before completion]";
const SHELL_FLAGS: [&str; 2] = [" -c", " -lc"];
const CHUNKS: [&str; 2] = [
    "/_meta/terminal_output_delta/data",
    "/_meta/terminal_output/data",
];
const EXIT_CODES: [&str; 2] = ["/rawOutput/exit_code", "/_meta/terminal_exit/exit_code"];
const NEVER_RAN: &str = "/_meta/claudeCode/nonExecutionKind";

#[derive(Debug, Default)]
pub struct Calls(Vec<Call>);

#[derive(Debug, Default)]
pub struct Call {
    fields: Map<String, Value>,
    chunks: String,
    never_ran: bool,
}

pub fn calls_in(history: &[Value]) -> Calls {
    let mut calls: Vec<Call> = Vec::new();
    let is_a_call = |update: &&Value| {
        let kind = update["sessionUpdate"].as_str();
        kind.is_some_and(|kind| UPDATES.contains(&kind))
    };
    for update in history.iter().filter(is_a_call) {
        let id = &update["toolCallId"];
        let known = calls
            .iter()
            .rposition(|call| call.fields.get("toolCallId") == Some(id));
        let at = known.unwrap_or_else(|| {
            calls.push(Call::default());
            calls.len() - 1
        });
        calls[at].add(update);
    }
    Calls(calls)
}

impl Call {
    pub fn add(&mut self, update: &Value) {
        let chunks = CHUNKS.iter().filter_map(|chunk| update.pointer(chunk));
        self.chunks.extend(chunks.filter_map(Value::as_str));
        self.never_ran |= update
            .pointer(NEVER_RAN)
            .is_some_and(|kind| !kind.is_null());
        let new = update.as_object().into_iter().flatten();
        let new = new.filter(|(_, value)| !value.is_null());
        let new = new.map(|(key, value)| (key.clone(), value.clone()));
        self.fields.extend(new);
    }

    fn whole(&self) -> Value {
        Value::Object(self.fields.clone())
    }

    fn status(&self) -> Option<&str> {
        self.fields.get("status").and_then(Value::as_str)
    }

    pub fn has_started(&self) -> bool {
        self.status() == Some(IN_PROGRESS)
    }

    pub fn only_reads(&self) -> bool {
        let kind = self.fields.get("kind").and_then(Value::as_str);
        kind.is_some_and(|kind| READ_KINDS.contains(&kind))
    }

    pub fn has_ended(&self) -> bool {
        matches!(self.status(), Some(COMPLETED | FAILED))
    }

    pub fn has_failed(&self) -> bool {
        self.status() == Some(FAILED) || self.exit_code().is_some_and(|code| code != 0)
    }

    pub fn has_passed(&self) -> bool {
        self.status() == Some(COMPLETED) && !self.has_failed() && !self.was_stopped()
    }

    pub fn was_stopped(&self) -> bool {
        self.never_ran || self.output().lines().any(|line| line == ABORTED)
    }

    fn exit_code(&self) -> Option<i64> {
        let whole = self.whole();
        let mut codes = EXIT_CODES.iter().filter_map(|code| whole.pointer(code));
        codes.find_map(Value::as_i64)
    }

    pub fn has_an_error(&self) -> bool {
        self.has_failed() && !self.was_stopped() && !self.output().trim().is_empty()
    }

    pub fn command(&self, requests: Option<&Requests>) -> Option<String> {
        request::command_line(&self.whole(), requests)
    }

    pub fn output(&self) -> String {
        if !self.chunks.is_empty() {
            return self.chunks.clone();
        }
        let mut texts = Vec::new();
        if let Some(value) = self.fields.get("content") {
            texts_under_text(value, &mut texts);
        }
        if texts.is_empty()
            && let Some(value) = self.fields.get("rawOutput")
        {
            all_texts(value, &mut texts);
        }
        texts.join("\n")
    }
}

impl Calls {
    #[cfg(test)]
    pub fn all(&self) -> &[Call] {
        &self.0
    }

    pub fn output_of(&self, command: &str, requests: Option<&Requests>) -> Option<String> {
        let mut newest_first = self.0.iter().rev().filter(|call| call.has_passed());
        let ran = newest_first.find(|call| {
            let line = call.command(requests);
            line.is_some_and(|line| ends_with(&line, command))
        });
        ran.map(Call::output)
    }

    pub fn opened(&self, url: &str, requests: Option<&Requests>) -> bool {
        let mut worked = self.0.iter().filter(|call| !call.has_failed());
        worked.any(|call| {
            let opened = request::url(&call.whole(), requests);
            opened.is_some_and(|opened| without_the_place(&opened) == without_the_place(url))
        })
    }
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

fn texts_under_text<'a>(value: &'a Value, texts: &mut Vec<&'a str>) {
    match value {
        Value::Array(values) => values.iter().for_each(|own| texts_under_text(own, texts)),
        Value::Object(fields) => {
            texts.extend(fields.get("text").and_then(Value::as_str));
            if let Some(content) = fields.get("content") {
                texts_under_text(content, texts);
            }
        }
        _ => {}
    }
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
pub mod samples {
    use serde_json::json;

    use super::*;

    pub fn requests() -> Requests {
        Requests {
            command: vec!["/rawInput/command".to_string()],
            url: vec!["/rawInput/url".to_string()],
            ..Requests::default()
        }
    }

    pub fn ran(id: &str, command: Value, status: &str, output: &str) -> [Value; 2] {
        let input = json!({ "command": command });
        let result = json!({ "stdout": output });
        [
            json!({"sessionUpdate": "tool_call", "toolCallId": id, "rawInput": input}),
            json!({"sessionUpdate": "tool_call_update", "toolCallId": id, "rawInput": null, "status": status, "rawOutput": result}),
        ]
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::samples::{ran, requests};
    use super::*;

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
    fn the_output_comes_in_each_form_an_agent_sends() {
        let chunk = |data: &str| json!({"sessionUpdate": "tool_call_update", "toolCallId": "1", "_meta": {"terminal_output_delta": {"data": data}}});
        let in_chunks = calls_in(&[chunk("one "), chunk("two")]);
        assert_eq!(in_chunks.all()[0].output(), "one two");
        let text = json!([{ "type": "content", "content": { "type": "text", "text": "three" } }]);
        let in_content = json!({"sessionUpdate": "tool_call", "toolCallId": "2", "content": text});
        assert_eq!(calls_in(&[in_content]).all()[0].output(), "three");
    }

    #[test]
    fn an_exit_code_says_that_a_command_failed() {
        let [call, mut result] = ran("1", json!("npm test"), "completed", "");
        for (code, failed) in [(0, false), (1, true)] {
            result["rawOutput"] = json!({ "exit_code": code });
            let calls = calls_in(&[call.clone(), result.clone()]);
            assert_eq!(calls.all()[0].has_failed(), failed);
        }
    }

    #[test]
    fn a_command_you_refused_has_no_error() {
        let [call, mut result] = ran("1", json!("npm test"), "failed", "You said no.");
        assert!(calls_in(&[call.clone(), result.clone()]).all()[0].has_an_error());
        result["_meta"] = json!({"claudeCode": {"nonExecutionKind": "user-rejected"}});
        assert!(!calls_in(&[call, result]).all()[0].has_an_error());
    }

    #[test]
    fn a_command_that_was_stopped_or_never_ended_didnt_pass() {
        let aborted = "```console\n3 passed\n[Command was aborted before completion]\n```";
        let call = |status: Option<&str>, text: &str| {
            let content =
                json!([{ "type": "content", "content": { "type": "text", "text": text } }]);
            let call = json!({"sessionUpdate": "tool_call", "toolCallId": "1", "status": status, "content": content});
            calls_in(&[call])
        };
        for (status, text, passed) in [
            (Some("completed"), "3 passed", true),
            (Some("completed"), aborted, false),
            (Some("in_progress"), "3 passed", false),
            (None, "3 passed", false),
        ] {
            let calls = call(status, text);
            assert_eq!(calls.all()[0].has_passed(), passed, "{status:?} {text}");
        }
        assert!(!call(Some("failed"), aborted).all()[0].has_an_error());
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
