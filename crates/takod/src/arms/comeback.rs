use serde_json::{Value, json};
use tako_protocol::arm::{FOLDER_ADDED, NEW_AGENT_SESSION, NEW_WORKTREE, SAVED_AS_A_FOLDER};

use super::YOUR_MESSAGE;
use super::queued::QueuedPrompt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    New,
    Replaced,
    Moved,
    Loaded,
    Resumed,
}

impl Opened {
    pub fn starts_empty(self) -> bool {
        matches!(self, Opened::New | Opened::Replaced | Opened::Moved)
    }

    pub fn has_old_work(self) -> bool {
        matches!(self, Opened::Loaded | Opened::Resumed)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Queued {
    pub prompt: QueuedPrompt,
    pub shown: Option<Value>,
}

#[derive(Debug, Clone, Default)]
pub struct Comeback {
    queue: Vec<Queued>,
    has_kept: bool,
    before: usize,
}

impl Comeback {
    pub fn new(queue: Vec<Queued>, kept: Option<Vec<Value>>) -> (Comeback, Vec<Value>) {
        let has_kept = kept.is_some();
        let history = kept.unwrap_or_else(|| yours(&queue));
        let comeback = Comeback {
            queue,
            has_kept,
            before: history.len(),
        };
        (comeback, history)
    }

    pub fn open(&self, history: &mut Vec<Value>, opened: Opened, replay: Vec<Value>) {
        let since = history.split_off(self.before.min(history.len()));
        let kept = std::mem::take(history);
        *history = match opened {
            Opened::Resumed if self.has_kept => joined(kept, replay),
            Opened::Loaded | Opened::Resumed => {
                joined(with_resent(replay, &self.queue), yours(&self.queue))
            }
            Opened::Replaced => self.below_a_marker(kept, replay),
            Opened::New if has_agent_work(&kept) => self.below_a_marker(kept, replay),
            Opened::New | Opened::Moved if self.has_kept => joined(kept, replay),
            Opened::New | Opened::Moved => joined(replay, self.sent_next()),
        };
        history.extend(since);
    }

    fn below_a_marker(&self, kept: Vec<Value>, replay: Vec<Value>) -> Vec<Value> {
        let above = if self.has_kept { kept } else { Vec::new() };
        let marked = joined(above, vec![json!({"sessionUpdate": NEW_AGENT_SESSION})]);
        joined(joined(marked, replay), self.sent_next())
    }

    fn sent_next(&self) -> Vec<Value> {
        self.queue.iter().filter_map(shown).collect()
    }
}

pub fn has_agent_work(kept: &[Value]) -> bool {
    kept.iter().any(|update| {
        let kind = &update["sessionUpdate"];
        kind != YOUR_MESSAGE
            && kind != NEW_WORKTREE
            && kind != FOLDER_ADDED
            && kind != SAVED_AS_A_FOLDER
    })
}

fn joined(mut first: Vec<Value>, then: Vec<Value>) -> Vec<Value> {
    first.extend(then);
    first
}

fn shown(queued: &Queued) -> Option<Value> {
    queued.shown.clone()
}

fn yours(queue: &[Queued]) -> Vec<Value> {
    queue
        .iter()
        .filter(|queued| matches!(queued.prompt, QueuedPrompt::Yours(_)))
        .filter_map(shown)
        .collect()
}

fn with_resent(mut replay: Vec<Value>, queue: &[Queued]) -> Vec<Value> {
    let resent = queue
        .iter()
        .find(|queued| matches!(queued.prompt, QueuedPrompt::Resend { .. }))
        .and_then(shown);
    if let Some(resent) = resent
        && !ends_with_your(&replay, &resent)
    {
        replay.push(resent);
    }
    replay
}

fn ends_with_your(replay: &[Value], prompt: &Value) -> bool {
    replay
        .iter()
        .rfind(|update| update["sessionUpdate"] == YOUR_MESSAGE)
        .is_some_and(|last| last["content"]["text"] == prompt["content"]["text"])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(who: &str, text: &str) -> Value {
        json!({
            "sessionUpdate": format!("{who}_message_chunk"),
            "content": {"type": "text", "text": text},
        })
    }

    fn you(text: &str) -> Value {
        message("user", text)
    }

    fn agent(text: &str) -> Value {
        message("agent", text)
    }

    fn queued(prompt: QueuedPrompt) -> Queued {
        let shown = prompt.yours().map(you);
        Queued { prompt, shown }
    }

    fn fix() -> QueuedPrompt {
        QueuedPrompt::Yours("Fix the bug".to_string())
    }

    fn test() -> QueuedPrompt {
        QueuedPrompt::Yours("Add a test".to_string())
    }

    fn resent_and_yours() -> Vec<Queued> {
        vec![queued(fix().sent_again()), queued(test())]
    }

    fn opened(
        queue: Vec<Queued>,
        kept: Option<Vec<Value>>,
        opened: Opened,
        replay: Vec<Value>,
    ) -> Vec<Value> {
        let (comeback, mut history) = Comeback::new(queue, kept);
        history.push(you("Sent since"));
        comeback.open(&mut history, opened, replay);
        assert_eq!(history.pop(), Some(you("Sent since")));
        history
    }

    #[test]
    fn a_load_shows_the_replay_and_not_what_tako_kept() {
        let kept = vec![you("Fix the bug"), agent("Half an ans"), you("Add a test")];
        let replay = vec![you("Fix the bug"), agent("Half an answer")];
        let history = opened(resent_and_yours(), Some(kept), Opened::Loaded, replay);
        assert_eq!(
            history,
            [
                you("Fix the bug"),
                agent("Half an answer"),
                you("Add a test")
            ]
        );
    }

    #[test]
    fn a_load_shows_the_resent_prompt_that_the_replay_lacks() {
        let history = opened(resent_and_yours(), None, Opened::Loaded, Vec::new());
        assert_eq!(history, [you("Fix the bug"), you("Add a test")]);
    }

    #[test]
    fn a_resume_shows_what_tako_kept_once() {
        let kept = vec![you("Fix the bug"), you("Add a test")];
        let history = opened(
            resent_and_yours(),
            Some(kept.clone()),
            Opened::Resumed,
            Vec::new(),
        );
        assert_eq!(history, kept);
    }

    fn marker() -> Value {
        json!({"sessionUpdate": NEW_AGENT_SESSION})
    }

    #[test]
    fn a_new_agent_session_after_work_shows_a_line_and_your_prompt_again() {
        let kept = vec![you("Fix the bug"), agent("Half an answer")];
        for how in [Opened::New, Opened::Replaced] {
            let queue = vec![queued(fix().going_on())];
            let history = opened(queue, Some(kept.clone()), how, Vec::new());
            assert_eq!(
                history,
                [
                    you("Fix the bug"),
                    agent("Half an answer"),
                    marker(),
                    you("Fix the bug"),
                ]
            );
        }
    }

    #[test]
    fn a_new_agent_session_before_any_work_shows_your_prompt_once() {
        let kept = vec![you("Fix the bug")];
        let queue = vec![queued(fix().sent_again())];
        let history = opened(queue, Some(kept.clone()), Opened::New, Vec::new());
        assert_eq!(history, kept);
    }

    #[test]
    fn a_new_worktree_isnt_work_of_the_agent() {
        let kept = vec![you("Fix the bug"), json!({"sessionUpdate": NEW_WORKTREE})];
        let queue = vec![queued(fix().sent_again())];
        let history = opened(queue, Some(kept.clone()), Opened::New, Vec::new());
        assert_eq!(history, kept);
    }

    #[test]
    fn a_replaced_agent_session_with_nothing_kept_still_shows_the_line() {
        let history = opened(resent_and_yours(), None, Opened::Replaced, Vec::new());
        assert_eq!(history, [marker(), you("Fix the bug"), you("Add a test")]);
    }

    #[test]
    fn a_resume_with_nothing_kept_shows_the_waiting_prompts() {
        let history = opened(resent_and_yours(), None, Opened::Resumed, Vec::new());
        assert_eq!(history, [you("Fix the bug"), you("Add a test")]);
    }
}
