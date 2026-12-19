use std::time::Duration;

use serde_json::Value;

pub const BATCH_GAP: Duration = Duration::from_millis(50);

const JOINED_KINDS: [&str; 2] = ["agent_message_chunk", "agent_thought_chunk"];

#[derive(Debug, Default)]
pub struct Batch {
    pending: Option<Value>,
}

impl Batch {
    pub fn add(&mut self, update: Value) -> Vec<Value> {
        if !is_text_chunk(&update) {
            return self.flush().into_iter().chain([update]).collect();
        }
        match self.pending.as_mut() {
            Some(pending) if same_message(pending, &update) => {
                append_text(pending, &update);
                Vec::new()
            }
            _ => self.pending.replace(update).into_iter().collect(),
        }
    }

    pub fn flush(&mut self) -> Option<Value> {
        self.pending.take()
    }

    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }
}

fn is_text_chunk(update: &Value) -> bool {
    let kind = update.get("sessionUpdate").and_then(Value::as_str);
    kind.is_some_and(|kind| JOINED_KINDS.contains(&kind)) && text_of(update).is_some()
}

fn text_of(update: &Value) -> Option<&str> {
    let content = update.get("content")?;
    if content.get("type")?.as_str()? != "text" {
        return None;
    }
    content.get("text")?.as_str()
}

fn same_message(pending: &Value, update: &Value) -> bool {
    pending.get("sessionUpdate") == update.get("sessionUpdate")
        && pending.get("messageId") == update.get("messageId")
}

fn append_text(pending: &mut Value, update: &Value) {
    let joined = format!(
        "{}{}",
        text_of(pending).unwrap_or_default(),
        text_of(update).unwrap_or_default()
    );
    if let Some(content) = pending.get_mut("content") {
        content["text"] = Value::String(joined);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn chunk(kind: &str, text: &str) -> Value {
        json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}})
    }

    #[test]
    fn joins_text_chunks_of_one_kind() {
        let mut batch = Batch::default();
        assert!(batch.add(chunk("agent_message_chunk", "Read")).is_empty());
        assert!(batch.add(chunk("agent_message_chunk", "ing")).is_empty());
        assert_eq!(batch.flush(), Some(chunk("agent_message_chunk", "Reading")));
        assert_eq!(batch.flush(), None);
    }

    #[test]
    fn a_new_kind_sends_the_joined_text_first() {
        let mut batch = Batch::default();
        batch.add(chunk("agent_thought_chunk", "Hmm"));
        let sent = batch.add(chunk("agent_message_chunk", "Done"));
        assert_eq!(sent, [chunk("agent_thought_chunk", "Hmm")]);
        assert!(batch.has_pending());
    }

    #[test]
    fn keeps_the_order_around_other_updates() {
        let mut batch = Batch::default();
        batch.add(chunk("agent_message_chunk", "Hi"));
        let tool_call =
            json!({"sessionUpdate": "tool_call", "toolCallId": "edit-1", "title": "Edit"});
        let sent = batch.add(tool_call.clone());
        assert_eq!(sent, [chunk("agent_message_chunk", "Hi"), tool_call]);
        assert!(!batch.has_pending());
    }

    #[test]
    fn passes_other_content_as_it_is() {
        let mut batch = Batch::default();
        let image = json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "image", "data": "", "mimeType": "image/png"}});
        assert_eq!(batch.add(image.clone()), [image]);
    }
}
