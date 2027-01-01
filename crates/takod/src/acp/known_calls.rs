use std::collections::HashMap;

use agent_client_protocol::v1::schema::{RequestPermissionRequest, ToolCallUpdate};
use serde_json::{Map, Value};

const TOOL_CALL: [&str; 2] = ["tool_call", "tool_call_update"];
const ID: &str = "toolCallId";
const STATUS: &str = "status";
const ENDED: [&str; 2] = ["completed", "failed"];
const SAY_WHAT_IT_DOES: [&str; 5] = ["title", "kind", "rawInput", "locations", "_meta"];

#[derive(Debug, Default)]
pub struct KnownCalls {
    open: HashMap<String, Map<String, Value>>,
}

impl KnownCalls {
    pub fn hear(&mut self, update: &Value) {
        let kind = update["sessionUpdate"].as_str().unwrap_or_default();
        let Some(id) = update[ID].as_str().filter(|_| TOOL_CALL.contains(&kind)) else {
            return;
        };
        if ENDED.contains(&update[STATUS].as_str().unwrap_or_default()) {
            self.open.remove(id);
            return;
        }
        let known = self.open.entry(id.to_string()).or_default();
        for field in SAY_WHAT_IT_DOES {
            if let Some(value) = update.get(field).filter(|value| !value.is_null()) {
                known.insert(field.to_string(), value.clone());
            }
        }
    }

    pub fn with(&self, update: &Value) -> Option<Value> {
        let kind = update["sessionUpdate"].as_str().unwrap_or_default();
        let id = update[ID].as_str().filter(|_| TOOL_CALL.contains(&kind))?;
        let mut call = self.open.get(id).cloned().unwrap_or_default();
        let news = update.as_object()?.iter();
        call.extend(
            news.filter(|(_, value)| !value.is_null())
                .map(|(field, value)| (field.clone(), value.clone())),
        );
        Some(Value::Object(call))
    }

    pub fn forget(&mut self) {
        self.open.clear();
    }

    pub fn fill(&self, mut request: RequestPermissionRequest) -> RequestPermissionRequest {
        if let Some(whole) = self.whole(&request.tool_call) {
            request.tool_call = whole;
        }
        request
    }

    fn whole(&self, asked: &ToolCallUpdate) -> Option<ToolCallUpdate> {
        let mut call = serde_json::to_value(asked).ok()?;
        let known = self.open.get(call[ID].as_str()?)?;
        let fields = call.as_object_mut()?;
        for (field, value) in known {
            if fields.get(field).is_none_or(Value::is_null) {
                fields.insert(field.clone(), value.clone());
            }
        }
        serde_json::from_value(call).ok()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn heard(updates: &[Value]) -> KnownCalls {
        let mut known = KnownCalls::default();
        for update in updates {
            known.hear(update);
        }
        known
    }

    fn search() -> Value {
        json!({
            "sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "tako: search",
            "kind": "search", "status": "in_progress",
            "rawInput": {"server": "tako", "tool": "search"},
        })
    }

    fn asked(known: &KnownCalls, tool_call: Value) -> Value {
        let tool_call: ToolCallUpdate = serde_json::from_value(tool_call).unwrap();
        let request = RequestPermissionRequest::new("s", tool_call, Vec::new());
        serde_json::to_value(known.fill(request).tool_call).unwrap()
    }

    #[test]
    fn a_request_with_only_an_id_gets_what_came_before() {
        let known = heard(&[search()]);
        let whole = asked(&known, json!({"toolCallId": "call-1", "kind": "execute"}));
        assert_eq!(whole["title"], "tako: search");
        assert_eq!(
            whole["rawInput"],
            json!({"server": "tako", "tool": "search"})
        );
        assert_eq!(whole["kind"], "execute");
    }

    #[test]
    fn what_the_request_says_wins() {
        let known = heard(&[search()]);
        let input = json!({"command": "rm -rf src"});
        let whole = asked(&known, json!({"toolCallId": "call-1", "rawInput": input}));
        assert_eq!(whole["rawInput"], input);
    }

    #[test]
    fn a_later_update_adds_to_the_call() {
        let input = json!({"server": "github", "tool": "create_issue"});
        let update = json!({"sessionUpdate": "tool_call_update", "toolCallId": "call-1", "title": null, "rawInput": input});
        let whole = asked(&heard(&[search(), update]), json!({"toolCallId": "call-1"}));
        assert_eq!(whole["rawInput"], input);
        assert_eq!(whole["title"], "tako: search");
    }

    #[test]
    fn the_end_of_a_call_still_says_what_it_did() {
        let known = heard(&[search()]);
        let ended = json!({"sessionUpdate": "tool_call_update", "toolCallId": "call-1", "status": "completed", "title": null});
        let whole = known.with(&ended).unwrap();
        assert_eq!(whole["title"], "tako: search");
        assert_eq!(whole["rawInput"]["tool"], "search");
        assert_eq!(whole["status"], "completed");
        let said = json!({"sessionUpdate": "agent_message_chunk", "content": {}});
        assert_eq!(known.with(&said), None);
    }

    #[test]
    fn another_call_or_one_that_ended_adds_nothing() {
        let ended = json!({"sessionUpdate": "tool_call_update", "toolCallId": "call-1", "status": "completed"});
        let only_an_id = json!({"toolCallId": "call-1"});
        assert_eq!(
            asked(&heard(&[search(), ended]), only_an_id.clone()),
            only_an_id
        );
        let other = json!({"toolCallId": "call-2"});
        assert_eq!(asked(&heard(&[search()]), other.clone()), other);
    }
}
