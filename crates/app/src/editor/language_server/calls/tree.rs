use std::collections::HashMap;
use std::path::Path;
use std::{fs, iter};

use gpui::{SharedString, Task};
use tako_protocol::language_server::{CallDirection, FunctionCall};

use super::labels;
use crate::editor::folders::SessionFolders;

pub type CallPath = Vec<usize>;

pub struct Call {
    pub function: FunctionCall,
    pub badge: Option<String>,
    pub place: SharedString,
    pub level: Level,
}

pub enum Level {
    Closed,
    Loading { _answer: Task<()> },
    Failed(SharedString),
    Loaded { is_open: bool, calls: Calls },
    Last,
}

pub struct Calls {
    pub calls: Vec<Call>,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Call(CallPath),
    Note { level: usize, text: SharedString },
}

pub struct Tree {
    first: Calls,
    direction: CallDirection,
    picked: CallPath,
    rows: Vec<Row>,
}

impl Calls {
    pub fn new(functions: Vec<FunctionCall>, total: usize, folders: &SessionFolders) -> Calls {
        let folders = folders.real();
        let mut known = HashMap::new();
        let calls = functions.into_iter().map(|function| {
            let path = &function.path;
            let (badge, shown_path) = known.entry(path.clone()).or_insert_with(|| {
                let real_path = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
                match folders.place_of(&real_path) {
                    Some(place) => (
                        Some(place.folder.badge.clone()),
                        place.path.display().to_string(),
                    ),
                    None => (None, file_name(path)),
                }
            });
            let level = if badge.is_some() {
                Level::Closed
            } else {
                Level::Last
            };
            Call {
                place: format!("{shown_path}:{}", function.at.start.line + 1).into(),
                badge: badge.clone(),
                level,
                function,
            }
        });
        let mut calls: Vec<Call> = calls.collect();
        calls.sort_by_key(|call| call.badge.is_none());
        Calls { calls, total }
    }

    fn call(&self, path: &[usize]) -> Option<&Call> {
        let (first, deeper) = path.split_first()?;
        let call = self.calls.get(*first)?;
        match (&call.level, deeper) {
            (_, []) => Some(call),
            (Level::Loaded { calls, .. }, deeper) => calls.call(deeper),
            _ => None,
        }
    }

    fn call_mut(&mut self, path: &[usize]) -> Option<&mut Call> {
        let (first, deeper) = path.split_first()?;
        let call = self.calls.get_mut(*first)?;
        if deeper.is_empty() {
            return Some(call);
        }
        match &mut call.level {
            Level::Loaded { calls, .. } => calls.call_mut(deeper),
            _ => None,
        }
    }

    fn add_rows(&self, parent: &[usize], direction: CallDirection, rows: &mut Vec<Row>) {
        for (index, call) in self.calls.iter().enumerate() {
            let path: CallPath = parent.iter().copied().chain(iter::once(index)).collect();
            let below = path.len();
            rows.push(Row::Call(path.clone()));
            let note = |text| Row::Note { level: below, text };
            match &call.level {
                Level::Loading { .. } => rows.push(note(labels::finding(direction).into())),
                Level::Failed(why) => rows.push(note(why.clone())),
                Level::Loaded {
                    is_open: true,
                    calls,
                } => calls.add_rows(&path, direction, rows),
                Level::Loaded { is_open: false, .. } | Level::Closed | Level::Last => {}
            }
        }
        let shown = self.calls.len();
        if self.total > shown {
            let text = labels::shows_only(self.total, shown).into();
            let level = parent.len();
            rows.push(Row::Note { level, text });
        }
    }
}

impl Level {
    pub fn loaded(calls: Calls) -> Level {
        if calls.calls.is_empty() {
            return Level::Last;
        }
        Level::Loaded {
            is_open: true,
            calls,
        }
    }

    pub fn is_open(&self) -> Option<bool> {
        match self {
            Level::Last => None,
            Level::Closed => Some(false),
            Level::Loading { .. } | Level::Failed(_) => Some(true),
            Level::Loaded { is_open, .. } => Some(*is_open),
        }
    }

    pub fn needs_an_answer(&self) -> bool {
        matches!(self, Level::Closed | Level::Failed(_))
    }
}

impl Tree {
    pub fn new(first: Calls, direction: CallDirection) -> Tree {
        let mut tree = Tree {
            first,
            direction,
            picked: vec![0],
            rows: Vec::new(),
        };
        tree.follow();
        tree
    }

    fn follow(&mut self) {
        self.rows.clear();
        self.first.add_rows(&[], self.direction, &mut self.rows);
    }

    pub fn count(&self) -> String {
        labels::count(self.first.total, self.first.calls.len())
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn picked(&self) -> &CallPath {
        &self.picked
    }

    pub fn picked_row(&self) -> usize {
        let is_picked = |row: &Row| matches!(row, Row::Call(path) if *path == self.picked);
        self.rows.iter().position(is_picked).unwrap_or_default()
    }

    pub fn call(&self, path: &[usize]) -> Option<&Call> {
        self.first.call(path)
    }

    pub fn pick(&mut self, path: &[usize]) {
        if self.call(path).is_some() {
            self.picked = path.to_vec();
        }
    }

    pub fn move_by_one(&mut self, step: isize) {
        let mut row = self.picked_row();
        while let Some(next) = row.checked_add_signed(step) {
            match self.rows.get(next) {
                Some(Row::Call(path)) => {
                    self.picked = path.clone();
                    return;
                }
                Some(Row::Note { .. }) => row = next,
                None => return,
            }
        }
    }

    pub fn set_level(&mut self, path: &[usize], level: Level) {
        if let Some(call) = self.first.call_mut(path) {
            call.level = level;
        }
        self.follow();
    }

    pub fn open(&mut self, path: &[usize]) {
        if let Some(call) = self.first.call_mut(path)
            && let Level::Loaded { is_open, .. } = &mut call.level
        {
            *is_open = true;
        }
        self.follow();
    }

    pub fn close(&mut self, path: &[usize]) {
        if let Some(call) = self.first.call_mut(path) {
            match &mut call.level {
                Level::Loaded { is_open, .. } => *is_open = false,
                Level::Loading { .. } | Level::Failed(_) => call.level = Level::Closed,
                Level::Closed | Level::Last => {}
            }
        }
        if self.picked.starts_with(path) {
            self.picked = path.to_vec();
        }
        self.follow();
    }

    pub fn step_in(&mut self) {
        let mut first = self.picked.clone();
        first.push(0);
        self.pick(&first);
    }

    pub fn step_out(&mut self) {
        if self.picked.len() > 1 {
            self.picked.pop();
        }
    }
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}
