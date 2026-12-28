use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde_json::Value;

const TOOL_CALL: [&str; 2] = ["tool_call", "tool_call_update"];
const READ: &str = "read";

#[derive(Debug, Default)]
pub struct Seen {
    calls: HashMap<String, Call>,
    newest: Option<String>,
    title: Option<String>,
}

#[derive(Debug, Default)]
struct Call {
    is_read: bool,
    paths: BTreeSet<PathBuf>,
}

impl Seen {
    pub fn add(&mut self, update: &Value) -> bool {
        let Some(id) = tool_call_in(update) else {
            return false;
        };
        let is_new = !self.calls.contains_key(id);
        let call = self.calls.entry(id.to_string()).or_default();
        if let Some(kind) = update["kind"].as_str() {
            call.is_read = kind == READ;
        }
        call.paths.extend(paths_in(update));
        if is_new {
            self.newest = Some(id.to_string());
        }
        let title = title_in(update).filter(|_| self.newest.as_deref() == Some(id));
        let has_a_new_title = title.is_some() && title != self.title;
        if has_a_new_title {
            self.title = title;
        }
        is_new || has_a_new_title
    }

    pub fn actions(&self) -> u32 {
        u32::try_from(self.calls.len()).unwrap_or(u32::MAX)
    }

    pub fn title(&self) -> Option<String> {
        self.title.clone()
    }

    pub fn files_read(&self) -> BTreeSet<&Path> {
        let reads = self.calls.values().filter(|call| call.is_read);
        reads
            .flat_map(|call| &call.paths)
            .map(PathBuf::as_path)
            .collect()
    }
}

fn tool_call_in(update: &Value) -> Option<&str> {
    let kind = update["sessionUpdate"].as_str()?;
    TOOL_CALL
        .contains(&kind)
        .then(|| update["toolCallId"].as_str())
        .flatten()
}

fn paths_in(update: &Value) -> impl Iterator<Item = PathBuf> {
    let locations = update["locations"].as_array().into_iter().flatten();
    locations.filter_map(|location| Some(PathBuf::from(location["path"].as_str()?)))
}

fn title_in(update: &Value) -> Option<String> {
    let first_line = update["title"].as_str()?.lines().next()?.trim();
    (!first_line.is_empty()).then(|| first_line.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn call(id: &str, title: &str) -> Value {
        json!({"sessionUpdate": "tool_call", "toolCallId": id, "title": title})
    }

    fn update(id: &str, mut fields: Value) -> Value {
        fields["sessionUpdate"] = json!("tool_call_update");
        fields["toolCallId"] = json!(id);
        fields
    }

    #[test]
    fn an_action_is_one_tool_call_with_all_its_updates() {
        let mut seen = Seen::default();
        assert!(seen.add(&call("1", "Read a.ts")));
        assert!(!seen.add(&update("1", json!({"status": "completed"}))));
        assert!(!seen.add(&json!({"sessionUpdate": "agent_message_chunk"})));
        assert!(seen.add(&call("2", "Edit b.ts")));
        assert_eq!(seen.actions(), 2);
    }

    #[test]
    fn the_title_is_the_newest_calls() {
        let mut seen = Seen::default();
        seen.add(&call("1", "Terminal"));
        assert!(seen.add(&update("1", json!({"title": "pnpm test\n--watch"}))));
        assert_eq!(seen.title().as_deref(), Some("pnpm test"));
        seen.add(&call("2", "Edit b.ts"));
        assert!(!seen.add(&update("1", json!({"title": "pnpm test: done"}))));
        assert_eq!(seen.title().as_deref(), Some("Edit b.ts"));
    }

    #[test]
    fn a_file_that_is_read_twice_counts_once() {
        let mut seen = Seen::default();
        let at = |path: &str| json!({"kind": "read", "locations": [{"path": path}]});
        for (id, path) in [("1", "/api/a.ts"), ("2", "/api/a.ts"), ("3", "/api/b.ts")] {
            seen.add(&call(id, "Read"));
            seen.add(&update(id, at(path)));
        }
        seen.add(&call("4", "Edit"));
        let edit = json!({"kind": "edit", "locations": [{"path": "/api/c.ts"}]});
        seen.add(&update("4", edit));
        let read = [Path::new("/api/a.ts"), Path::new("/api/b.ts")];
        assert_eq!(seen.files_read(), BTreeSet::from(read));
    }
}
