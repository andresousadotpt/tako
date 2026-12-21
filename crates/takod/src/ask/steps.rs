use serde_json::Value;

const KEPT: usize = 3;

pub fn last(history: &[Value]) -> Vec<String> {
    let mut calls: Vec<(&str, &str)> = Vec::new();
    for update in history {
        let Some(call) = text(update, "toolCallId") else {
            continue;
        };
        let Some(title) = text(update, "title").and_then(first_line) else {
            continue;
        };
        match calls.iter_mut().find(|(known, _)| *known == call) {
            Some((_, known_title)) => *known_title = title,
            None => calls.push((call, title)),
        }
    }
    let older = calls.len().saturating_sub(KEPT);
    calls[older..]
        .iter()
        .map(|(_, title)| title.to_string())
        .collect()
}

fn text<'a>(update: &'a Value, field: &str) -> Option<&'a str> {
    update.get(field)?.as_str()
}

fn first_line(title: &str) -> Option<&str> {
    title.trim().lines().next()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn call(id: &str, title: &str) -> Value {
        json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": title})
    }

    #[test]
    fn keeps_the_last_three_tool_calls_in_order() {
        let history = [
            call("1", "Read a.ts"),
            json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "Hi"}}),
            call("2", "Read b.ts"),
            call("3", "Edit b.ts"),
            call("4", "Run pnpm test"),
        ];
        assert_eq!(last(&history), ["Read b.ts", "Edit b.ts", "Run pnpm test"]);
    }

    #[test]
    fn a_later_title_replaces_the_first_one() {
        let history = [
            call("1", "Terminal"),
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "1", "title": "Run ls\npwd"}),
            json!({"sessionUpdate": "tool_call_update", "toolCallId": "1", "status": "completed"}),
        ];
        assert_eq!(last(&history), ["Run ls"]);
    }

    #[test]
    fn no_tool_call_gives_no_step() {
        assert!(last(&[]).is_empty());
    }
}
