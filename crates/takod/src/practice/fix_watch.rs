use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

use super::calls::{Call, UPDATES};
use super::fixed_error::FixedError;
use super::folder_trees::FolderTrees;
use crate::agents::requests::Requests;

const ID: &str = "toolCallId";
const RAN_IN: &str = "/rawInput/cwd";
const SUBAGENT: &str = "/_meta/claudeCode/parentToolUseId";

#[derive(Debug, Default)]
pub struct FixWatch {
    heard: u64,
    open: HashMap<String, Open>,
    failed: HashMap<Command, Failed>,
    left: Option<String>,
    may_be_changed_by_others: bool,
}

#[derive(Debug, Default)]
struct Open {
    number: u64,
    subagent: Option<String>,
    call: Call,
    ran_in: Option<String>,
    command: Option<Command>,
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

impl Open {
    fn add(&mut self, update: &Value, requests: Option<&Requests>) {
        self.call.add(update);
        let text = |field: &str| update.pointer(field).and_then(Value::as_str);
        if let Some(folder) = text(RAN_IN) {
            self.ran_in = Some(folder.to_string());
        }
        if let Some(subagent) = text(SUBAGENT) {
            self.subagent = Some(subagent.to_string());
        }
        self.command = self.call.command(requests).map(|line| Command {
            line,
            ran_in: self.ran_in.clone(),
        });
    }

    fn waits_for(&self, other: &Open) -> bool {
        other.number < self.number && other.subagent == self.subagent
    }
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
        self.heard += 1;
        let open = self.open.entry(id.to_string()).or_insert_with(|| Open {
            number: self.heard,
            ..Open::default()
        });
        let is_new = open.command.is_none();
        open.add(update, watched.requests);
        if !open.call.has_ended() {
            let command = open.command.as_ref().filter(|_| is_new);
            if command.is_some_and(|own| self.failed.contains_key(own)) {
                open.before = tree_now(watched.trees);
            }
            return None;
        }
        let open = self.open.remove(id)?;
        self.another_call_ended(&open, watched.trees);
        if turn_was_stopped || open.call.was_stopped() {
            return None;
        }
        let command = open.command?;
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

    fn another_call_ended(&mut self, ended: &Open, trees: &FolderTrees) {
        if ended.call.only_reads() {
            return;
        }
        let open = self.open.values_mut();
        let may_wait = open.filter(|own| own.before.is_some() && !own.call.has_started());
        let (waiting, unclear): (Vec<_>, Vec<_>) = may_wait.partition(|own| own.waits_for(ended));
        unclear.into_iter().for_each(|own| own.before = None);
        if !waiting.is_empty() {
            let now = tree_now(trees);
            let waiting = waiting.into_iter();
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
