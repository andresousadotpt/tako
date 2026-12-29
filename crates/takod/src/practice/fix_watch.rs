use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

use super::calls::{Call, UPDATES};
use super::fixed_error::FixedError;
use super::folder_trees::FolderTrees;
use crate::agents::requests::Requests;

const ID: &str = "toolCallId";
const RAN_IN: &str = "/rawInput/cwd";

#[derive(Debug, Default)]
pub struct FixWatch {
    open: HashMap<String, Open>,
    failed: HashMap<Command, Failed>,
    left: Option<String>,
    may_be_changed_by_others: bool,
}

#[derive(Debug, Default)]
struct Open {
    call: Call,
    ran_in: Option<String>,
    before: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Command {
    line: String,
    ran_in: Option<String>,
}

#[derive(Debug)]
struct Failed {
    output: String,
    tree: String,
}

pub struct Watched<'a> {
    pub trees: &'a FolderTrees,
    pub is_shown: &'a dyn Fn(&Path) -> bool,
    pub requests: Option<&'a Requests>,
}

pub fn is_about_a_call(update: &Value) -> bool {
    let kind = update["sessionUpdate"].as_str();
    kind.is_some_and(|kind| UPDATES.contains(&kind))
}

impl FixWatch {
    pub fn forget(&mut self) {
        self.open.clear();
        self.failed.clear();
        self.left = None;
    }

    pub fn turn_began(&mut self, trees: Option<&FolderTrees>, holds_the_folder: bool) {
        self.may_be_changed_by_others = !holds_the_folder;
        let left = self.left.take();
        if self.failed.is_empty() {
            return;
        }
        let is_as_left = holds_the_folder && left.is_some() && trees.and_then(tree_now) == left;
        if !is_as_left {
            self.failed.clear();
        }
    }

    pub fn turn_ended(&mut self, trees: Option<&FolderTrees>) {
        self.open.clear();
        let has_failed = !self.failed.is_empty();
        self.left = trees.filter(|_| has_failed).and_then(tree_now);
    }

    pub fn hear(
        &mut self,
        watched: &Watched,
        update: &Value,
        turn_was_stopped: bool,
    ) -> Option<FixedError> {
        if self.may_be_changed_by_others || !is_about_a_call(update) {
            return None;
        }
        let id = update[ID].as_str()?;
        let open = self.open.entry(id.to_string()).or_default();
        open.call.add(update);
        if let Some(folder) = update.pointer(RAN_IN).and_then(Value::as_str) {
            open.ran_in = Some(folder.to_string());
        }
        let command = open.call.command(watched.requests).map(|line| Command {
            line,
            ran_in: open.ran_in.clone(),
        });
        if !open.call.has_ended() {
            let runs_again = command.is_some_and(|own| self.failed.contains_key(&own));
            if runs_again && open.before.is_none() {
                open.before = tree_now(watched.trees);
            }
            return None;
        }
        let open = self.open.remove(id)?;
        self.another_call_ended(watched.trees);
        if turn_was_stopped || open.call.was_stopped() {
            return None;
        }
        let command = command?;
        if open.call.has_failed() {
            self.failed.remove(&command);
            if open.call.has_an_error()
                && let Some(tree) = tree_now(watched.trees)
            {
                let output = open.call.output();
                self.failed.insert(command, Failed { output, tree });
            }
            return None;
        }
        if !open.call.has_passed() {
            return None;
        }
        let failed = self.failed.remove(&command)?;
        let edits = watched
            .trees
            .edits(&failed.tree, &open.before?, watched.is_shown)
            .inspect_err(|error| tracing::warn!(%error, "can't compare a folder between two runs"))
            .ok()?;
        FixedError::of(&failed.output, &edits, command.line)
    }

    fn another_call_ended(&mut self, trees: &FolderTrees) {
        let waiting = self.open.values_mut().filter(|own| own.before.is_some());
        let mut waiting = waiting.peekable();
        if waiting.peek().is_some() {
            let now = tree_now(trees);
            waiting.for_each(|own| own.before.clone_from(&now));
        }
    }
}

fn tree_now(trees: &FolderTrees) -> Option<String> {
    trees
        .now()
        .inspect_err(|error| tracing::warn!(%error, "can't see what a folder holds"))
        .ok()
}

#[cfg(test)]
mod tests;
