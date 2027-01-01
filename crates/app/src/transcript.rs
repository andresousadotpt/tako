use std::path::PathBuf;

use agent_client_protocol_schema::v1::{
    ContentBlock, ContentChunk, Notice, SessionUpdate, ToolCallContent, ToolCallLocation,
    ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
};
use serde_json::Value;
use tako_protocol::arm::{
    FolderAddedUpdate, NEW_AGENT_SESSION, NewWorktreeUpdate, SavedAsAFolderUpdate,
    WritesInYourFolderUpdate,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    You(String),
    Text(String),
    Thought(String),
    Tool(ToolEntry),
    Notice(String),
    TurnEnded(String),
    NewAgentSession,
    NewWorktree(NewWorktreeUpdate),
    WritesInYourFolder(WritesInYourFolderUpdate),
    FolderAdded(FolderAddedUpdate),
    SavedAsAFolder(SavedAsAFolderUpdate),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolEntry {
    pub id: String,
    pub title: String,
    pub kind: ToolKind,
    pub status: ToolCallStatus,
    pub locations: Vec<ToolCallLocation>,
    pub content: Vec<ToolContent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolContent {
    Text(String),
    Diff {
        path: PathBuf,
        added: usize,
        removed: usize,
    },
    Terminal(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChunkKind {
    You,
    Text,
    Thought,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Transcript {
    entries: Vec<Entry>,
    revisions: Vec<u64>,
    revision: u64,
    last_message: Option<String>,
}

impl Transcript {
    pub fn from_updates(updates: &[Value]) -> Transcript {
        let mut transcript = Transcript::default();
        for update in updates {
            transcript.apply(update);
        }
        transcript
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn start_of_turn(&self, turns_after: usize) -> Option<usize> {
        let newest_first = self.entries.iter().enumerate().rev();
        newest_first
            .filter(|(_, entry)| matches!(entry, Entry::You(_)))
            .nth(turns_after)
            .map(|(place, _)| place)
    }

    pub fn first_answer_to_you(&self) -> Option<usize> {
        let is_text = |entry: &Entry| matches!(entry, Entry::Text(_));
        let spoke = self.entries.iter().position(is_text)?;
        let is_yours = |entry: &Entry| matches!(entry, Entry::You(_));
        let asked = self.entries[spoke..].iter().position(is_yours)?;
        Some(spoke + asked)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn changed_since(&self, revision: u64) -> impl Iterator<Item = usize> + '_ {
        self.revisions
            .iter()
            .enumerate()
            .filter(move |(_, changed)| **changed > revision)
            .map(|(index, _)| index)
    }

    pub fn apply(&mut self, update: &Value) -> bool {
        if update["sessionUpdate"] == NEW_AGENT_SESSION {
            self.push(Entry::NewAgentSession);
            return true;
        }
        if let Some(new) = NewWorktreeUpdate::of(update) {
            self.push(Entry::NewWorktree(new));
            return true;
        }
        if let Some(writes) = WritesInYourFolderUpdate::of(update) {
            self.push(Entry::WritesInYourFolder(writes));
            return true;
        }
        if let Some(added) = FolderAddedUpdate::of(update) {
            self.push(Entry::FolderAdded(added));
            return true;
        }
        if let Some(saved) = SavedAsAFolderUpdate::of(update) {
            self.push(Entry::SavedAsAFolder(saved));
            return true;
        }
        match serde_json::from_value::<SessionUpdate>(update.clone()) {
            Ok(update) => self.apply_update(update),
            Err(error) => {
                tracing::warn!(%error, "can't read an arm update");
                false
            }
        }
    }

    pub fn end_turn(&mut self, stop_reason: &str) {
        self.push(Entry::TurnEnded(stop_reason.to_string()));
    }

    fn apply_update(&mut self, update: SessionUpdate) -> bool {
        match update {
            SessionUpdate::UserMessageChunk(chunk) => self.add_chunk(ChunkKind::You, chunk),
            SessionUpdate::AgentMessageChunk(chunk) => self.add_chunk(ChunkKind::Text, chunk),
            SessionUpdate::AgentThoughtChunk(chunk) => self.add_chunk(ChunkKind::Thought, chunk),
            SessionUpdate::ToolCall(call) => self.change_tool(ToolCallUpdate::from(call)),
            SessionUpdate::ToolCallUpdate(update) => self.change_tool(update),
            SessionUpdate::Notice(notice) => {
                self.push(Entry::Notice(notice_text(notice)));
                true
            }
            _ => false,
        }
    }

    fn add_chunk(&mut self, kind: ChunkKind, chunk: ContentChunk) -> bool {
        let ContentBlock::Text(content) = chunk.content else {
            return false;
        };
        let message = chunk.message_id.map(|id| id.0.to_string());
        let joins = self.joins_last(kind, message.as_deref());
        match self.entries.last_mut() {
            Some(Entry::You(text) | Entry::Text(text) | Entry::Thought(text)) if joins => {
                text.push_str(&content.text);
                self.touch(self.entries.len() - 1);
            }
            _ => self.push(chunk_entry(kind, content.text)),
        }
        self.last_message = message;
        true
    }

    fn joins_last(&self, kind: ChunkKind, message: Option<&str>) -> bool {
        let last_kind = match self.entries.last() {
            Some(Entry::You(_)) => ChunkKind::You,
            Some(Entry::Text(_)) => ChunkKind::Text,
            Some(Entry::Thought(_)) => ChunkKind::Thought,
            _ => return false,
        };
        if last_kind != kind {
            return false;
        }
        match (self.last_message.as_deref(), message) {
            (Some(last), Some(next)) => last == next,
            _ => kind != ChunkKind::You,
        }
    }

    fn change_tool(&mut self, update: ToolCallUpdate) -> bool {
        let id = update.tool_call_id.0.to_string();
        let existing = self
            .entries
            .iter_mut()
            .enumerate()
            .find_map(|entry| match entry {
                (index, Entry::Tool(tool)) if tool.id == id => Some((index, tool)),
                _ => None,
            });
        match existing {
            Some((index, tool)) => {
                tool.merge(update.fields);
                self.touch(index);
            }
            None => {
                let mut tool = ToolEntry {
                    id,
                    ..ToolEntry::default()
                };
                tool.merge(update.fields);
                self.push(Entry::Tool(tool));
            }
        }
        true
    }

    fn push(&mut self, entry: Entry) {
        self.entries.push(entry);
        self.revisions.push(0);
        self.touch(self.entries.len() - 1);
        self.last_message = None;
    }

    fn touch(&mut self, index: usize) {
        self.revision += 1;
        self.revisions[index] = self.revision;
    }
}

impl ToolEntry {
    fn merge(&mut self, fields: ToolCallUpdateFields) {
        if let Some(title) = fields.title {
            self.title = title;
        }
        if let Some(kind) = fields.kind {
            self.kind = kind;
        }
        if let Some(status) = fields.status {
            self.status = status;
        }
        if let Some(locations) = fields.locations {
            self.locations = locations;
        }
        if let Some(content) = fields.content {
            self.content = content.into_iter().filter_map(short_content).collect();
        }
    }
}

fn chunk_entry(kind: ChunkKind, text: String) -> Entry {
    match kind {
        ChunkKind::You => Entry::You(text),
        ChunkKind::Text => Entry::Text(text),
        ChunkKind::Thought => Entry::Thought(text),
    }
}

fn notice_text(notice: Notice) -> String {
    match notice.description {
        Some(description) => format!("{}\n{description}", notice.title),
        None => notice.title,
    }
}

fn short_content(content: ToolCallContent) -> Option<ToolContent> {
    match content {
        ToolCallContent::Content(content) => match content.content {
            ContentBlock::Text(text) => Some(ToolContent::Text(text.text)),
            _ => None,
        },
        ToolCallContent::Diff(diff) => {
            let (added, removed) =
                changed_lines(diff.old_text.as_deref().unwrap_or(""), &diff.new_text);
            Some(ToolContent::Diff {
                path: diff.path,
                added,
                removed,
            })
        }
        ToolCallContent::Terminal(terminal) => {
            Some(ToolContent::Terminal(terminal.terminal_id.0.to_string()))
        }
        _ => None,
    }
}

fn changed_lines(old: &str, new: &str) -> (usize, usize) {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let same_start = old
        .iter()
        .zip(&new)
        .take_while(|(old, new)| old == new)
        .count();
    let same_end = old[same_start..]
        .iter()
        .rev()
        .zip(new[same_start..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    (
        new.len() - same_start - same_end,
        old.len() - same_start - same_end,
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn chunk(kind: &str, text: &str) -> Value {
        json!({"sessionUpdate": kind, "content": {"type": "text", "text": text}})
    }

    fn chunk_in(kind: &str, text: &str, message: &str) -> Value {
        json!({
            "sessionUpdate": kind,
            "content": {"type": "text", "text": text},
            "messageId": message,
        })
    }

    fn tool(entry: &Entry) -> &ToolEntry {
        match entry {
            Entry::Tool(tool) => tool,
            other => panic!("{other:?} isn't a tool call"),
        }
    }

    #[test]
    fn your_question_comes_after_what_the_arm_said() {
        let first = |kinds: &[&str]| {
            let updates: Vec<Value> = kinds.iter().map(|kind| chunk(kind, "Text.")).collect();
            Transcript::from_updates(&updates).first_answer_to_you()
        };
        let (you, arm) = ("user_message_chunk", "agent_message_chunk");
        assert_eq!(first(&[you, arm]), None);
        assert_eq!(first(&[you, arm, you, arm]), Some(2));
        assert_eq!(first(&[arm, you]), Some(1));
    }

    #[test]
    fn text_chunks_join_into_one_entry() {
        let transcript = Transcript::from_updates(&[
            chunk("agent_message_chunk", "I found "),
            chunk("agent_message_chunk", "withRetry()."),
        ]);
        assert_eq!(
            transcript.entries(),
            [Entry::Text("I found withRetry().".to_string())]
        );
    }

    #[test]
    fn thoughts_join_apart_from_text() {
        let transcript = Transcript::from_updates(&[
            chunk("agent_thought_chunk", "Look at "),
            chunk("agent_thought_chunk", "lib/net.ts."),
            chunk("agent_message_chunk", "Done."),
        ]);
        assert_eq!(
            transcript.entries(),
            [
                Entry::Thought("Look at lib/net.ts.".to_string()),
                Entry::Text("Done.".to_string()),
            ]
        );
    }

    #[test]
    fn a_new_message_id_starts_a_new_entry() {
        let transcript = Transcript::from_updates(&[
            chunk_in("agent_message_chunk", "One.", "m1"),
            chunk_in("agent_message_chunk", "Two.", "m2"),
        ]);
        assert_eq!(transcript.entries().len(), 2);
    }

    #[test]
    fn your_prompts_show_in_order_each_on_its_own() {
        let transcript = Transcript::from_updates(&[
            chunk("user_message_chunk", "Add retry to the sync client."),
            chunk("agent_message_chunk", "Done."),
            chunk("user_message_chunk", "Now add a test."),
            chunk("user_message_chunk", "And run it."),
        ]);
        assert_eq!(
            transcript.entries(),
            [
                Entry::You("Add retry to the sync client.".to_string()),
                Entry::Text("Done.".to_string()),
                Entry::You("Now add a test.".to_string()),
                Entry::You("And run it.".to_string()),
            ]
        );
    }

    #[test]
    fn a_tool_call_update_changes_its_tool_call() {
        let transcript = Transcript::from_updates(&[
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "call-1",
                "title": "Read lib/net.ts",
                "kind": "read",
                "status": "pending",
                "locations": [{"path": "/Users/example/repos/api/lib/net.ts"}],
            }),
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "call-1",
                "status": "completed",
                "content": [{"type": "content", "content": {"type": "text", "text": "42 lines"}}],
            }),
        ]);
        let [entry] = transcript.entries() else {
            panic!("expected one entry, got {:?}", transcript.entries());
        };
        let tool = tool(entry);
        assert_eq!(tool.title, "Read lib/net.ts");
        assert_eq!(tool.kind, ToolKind::Read);
        assert_eq!(tool.status, ToolCallStatus::Completed);
        assert_eq!(tool.locations.len(), 1);
        assert_eq!(tool.content, [ToolContent::Text("42 lines".to_string())]);
    }

    #[test]
    fn a_tool_call_update_before_its_tool_call_makes_one_entry() {
        let transcript = Transcript::from_updates(&[
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "call-1",
                "status": "in_progress",
            }),
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "call-1",
                "title": "Run pnpm test",
                "kind": "execute",
            }),
        ]);
        let [entry] = transcript.entries() else {
            panic!("expected one entry, got {:?}", transcript.entries());
        };
        assert_eq!(tool(entry).title, "Run pnpm test");
        assert_eq!(tool(entry).kind, ToolKind::Execute);
    }

    #[test]
    fn a_diff_shows_its_path_and_line_counts() {
        let transcript = Transcript::from_updates(&[json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "call-1",
            "title": "Edit client.ts",
            "kind": "edit",
            "content": [{
                "type": "diff",
                "path": "/Users/example/repos/api/src/sync/client.ts",
                "oldText": "a\nb\nc\nd\n",
                "newText": "a\nB\nnew\nnew\nd\n",
            }],
        })]);
        assert_eq!(
            tool(&transcript.entries()[0]).content,
            [ToolContent::Diff {
                path: PathBuf::from("/Users/example/repos/api/src/sync/client.ts"),
                added: 3,
                removed: 2,
            }]
        );
    }

    #[test]
    fn a_new_file_counts_every_line_as_added() {
        assert_eq!(changed_lines("", "one\ntwo\n"), (2, 0));
    }

    #[test]
    fn a_tool_call_breaks_the_text_into_two_entries() {
        let transcript = Transcript::from_updates(&[
            chunk("agent_message_chunk", "First."),
            json!({"sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "Read"}),
            chunk("agent_message_chunk", "Second."),
        ]);
        assert_eq!(transcript.entries().len(), 3);
    }

    #[test]
    fn a_notice_and_a_turn_end_add_entries() {
        let mut transcript = Transcript::from_updates(&[json!({
            "sessionUpdate": "notice",
            "severity": "warning",
            "title": "Context is almost full",
        })]);
        transcript.end_turn("end_turn");
        assert_eq!(
            transcript.entries(),
            [
                Entry::Notice("Context is almost full".to_string()),
                Entry::TurnEnded("end_turn".to_string()),
            ]
        );
    }

    #[test]
    fn updates_tako_reads_elsewhere_add_no_entry() {
        let mut transcript = Transcript::default();
        let usage = json!({"sessionUpdate": "usage_update", "used": 100, "size": 1000});
        let mode = json!({"sessionUpdate": "current_mode_update", "currentModeId": "ask"});
        let plan = json!({"sessionUpdate": "plan", "entries": []});
        assert!(!transcript.apply(&usage));
        assert!(!transcript.apply(&mode));
        assert!(!transcript.apply(&plan));
        assert!(transcript.entries().is_empty());
    }

    #[test]
    fn the_app_reads_updates_with_the_schema_takod_uses() {
        let lock = include_str!("../../../Cargo.lock");
        let schemas = lock
            .matches("name = \"agent-client-protocol-schema\"")
            .count();
        assert_eq!(schemas, 1, "Cargo.lock holds two ACP schema versions");
    }

    #[test]
    fn changed_since_lists_the_entries_that_changed_after_a_revision() {
        let mut transcript = Transcript::from_updates(&[
            json!({"sessionUpdate": "tool_call", "toolCallId": "call-1", "title": "Read"}),
            chunk("agent_message_chunk", "Reading."),
        ]);
        let seen = transcript.revision();
        transcript.apply(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "call-1",
            "status": "completed",
        }));
        transcript.apply(&chunk("agent_thought_chunk", "Next."));
        let changed: Vec<usize> = transcript.changed_since(seen).collect();
        assert_eq!(changed, [0, 2]);
    }

    #[test]
    fn an_update_that_doesnt_parse_adds_no_entry() {
        let mut transcript = Transcript::default();
        assert!(!transcript.apply(&json!({"sessionUpdate": "from_the_future"})));
        assert!(!transcript.apply(&json!({"text": "no type"})));
        assert!(transcript.entries().is_empty());
    }
}
