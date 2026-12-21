use serde_json::Value;

const KEPT_FIELDS: [&str; 4] = ["sessionUpdate", "toolCallId", "kind", "status"];
const KEPT_OPTION_FIELDS: [&str; 2] = ["optionId", "kind"];

pub fn redact_shown(shown: Value, known_values: &[String]) -> Value {
    redact_except(&KEPT_FIELDS, shown, known_values)
}

pub fn redact_options(options: Vec<Value>, known_values: &[String]) -> Value {
    options
        .into_iter()
        .map(|option| redact_except(&KEPT_OPTION_FIELDS, option, known_values))
        .collect()
}

fn redact_except(kept: &[&str], mut shown: Value, known_values: &[String]) -> Value {
    match &mut shown {
        Value::Object(fields) => fields
            .iter_mut()
            .filter(|(name, _)| !kept.contains(&name.as_str()))
            .for_each(|(_, field)| redact_every_text(field, known_values)),
        other => redact_every_text(other, known_values),
    }
    shown
}

fn redact_every_text(value: &mut Value, known_values: &[String]) {
    match value {
        Value::String(text) => *text = tako_redact::redact(text, known_values),
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| redact_every_text(item, known_values)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|field| redact_every_text(field, known_values)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tako_redact::REDACTED;
    use tako_testkit::sample;

    use super::*;

    fn known() -> Vec<String> {
        vec![sample::password()]
    }

    #[test]
    fn redacts_a_text_chunk() {
        let token = sample::github_token();
        for kind in [
            "user_message_chunk",
            "agent_message_chunk",
            "agent_thought_chunk",
        ] {
            let update = json!({"sessionUpdate": kind, "content": {"type": "text", "text": format!("use {token}")}});
            let shown = redact_shown(update, &known());
            assert_eq!(shown["content"]["text"], format!("use {REDACTED}"));
            assert_eq!(shown["sessionUpdate"], kind);
        }
    }

    #[test]
    fn redacts_every_text_of_a_tool_call() {
        let token = sample::github_token();
        let value = sample::password();
        let update = json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "run-1",
            "kind": "execute",
            "status": "completed",
            "title": format!("curl -H {token}"),
            "rawInput": {"command": ["curl", value]},
            "rawOutput": {"stdout": format!("got {value}")},
            "content": [
                {"type": "content", "content": {"type": "text", "text": token}},
                {"type": "diff", "path": "/repo/.env", "oldText": null, "newText": format!("KEY={value}")}
            ],
        });
        let shown = redact_shown(update, &known());
        assert_eq!(
            shown,
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "run-1",
                "kind": "execute",
                "status": "completed",
                "title": format!("curl -H {REDACTED}"),
                "rawInput": {"command": ["curl", REDACTED]},
                "rawOutput": {"stdout": format!("got {REDACTED}")},
                "content": [
                    {"type": "content", "content": {"type": "text", "text": REDACTED}},
                    {"type": "diff", "path": "/repo/.env", "oldText": null, "newText": format!("KEY={REDACTED}")}
                ],
            })
        );
    }

    #[test]
    fn keeps_the_ids_and_type_names() {
        let value = "run-1".to_string();
        let update = json!({"sessionUpdate": "tool_call", "toolCallId": "run-1", "kind": "execute", "status": "pending", "title": "run-1"});
        let shown = redact_shown(update, &[value]);
        assert_eq!(shown["toolCallId"], "run-1");
        assert_eq!(shown["title"], REDACTED);
    }

    #[test]
    fn leaves_an_update_with_no_secret_as_it_is() {
        let update = json!({"sessionUpdate": "usage_update", "used": 84210, "size": 200000});
        assert_eq!(redact_shown(update.clone(), &known()), update);
    }
}
