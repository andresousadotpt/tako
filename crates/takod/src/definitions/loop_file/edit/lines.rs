use std::ops::Range;
use std::path::Path;

use serde_json::Value;

use super::brackets::{self, Owner};
use crate::yaml;

const ITEM: &str = "- ";
const STAGES: &str = "stages";
const COMMENT: &str = " #";
const NESTED: usize = 4;
const LINE_FEED: &str = "\n";
const RETURN_AND_LINE_FEED: &str = "\r\n";

#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Line(String),
    Number(u8),
    Names(Vec<String>),
    Text(String),
    Block(Vec<(&'static str, Option<FieldValue>)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lines {
    lines: Vec<String>,
    after_the_list: Vec<String>,
    ending: &'static str,
}

#[derive(Debug, Clone, Copy)]
struct Place {
    first: usize,
    end: usize,
    indent: usize,
}

impl Lines {
    pub fn of(text: &str) -> Lines {
        let first = text.split_inclusive(LINE_FEED).next();
        let ends_in_both = first.is_some_and(|line| line.ends_with(RETURN_AND_LINE_FEED));
        Lines {
            lines: text.lines().map(str::to_string).collect(),
            after_the_list: Vec::new(),
            ending: match ends_in_both {
                true => RETURN_AND_LINE_FEED,
                false => LINE_FEED,
            },
        }
    }

    pub fn text(&self) -> String {
        let all = self.lines.iter().chain(&self.after_the_list);
        all.map(|line| format!("{line}{}", self.ending)).collect()
    }

    pub fn with_the_list_in_a_block(&self, entries: &[Vec<(&str, FieldValue)>]) -> Option<Lines> {
        let first = self.lines.iter().position(|line| starts(line, STAGES))?;
        let colon = self.lines[first].find(':')?;
        let list = brackets::read(&self.lines, first, colon + 1)?;
        if list.items != entries.len() {
            return None;
        }
        let comments_of = |wanted: Owner| {
            let own = list.comments.iter().filter(move |(of, _)| *of == wanted);
            own.map(|(_, comment)| comment)
        };
        let after_the_bracket = comments_of(Owner::TheClosingBracket);
        let mut on_the_first_line = comments_of(Owner::TheFirstLine).chain(after_the_bracket);
        let mut lines = self.lines[..first].to_vec();
        let mut key = self.lines[first][..=colon].to_string();
        if let Some(comment) = on_the_first_line.next() {
            key = format!("{key} {comment}");
        }
        lines.push(key);
        let indented = |comment: &String| format!("{}{comment}", spaces(NESTED));
        for (at, fields) in entries.iter().enumerate() {
            lines.extend(comments_of(Owner::Item(at)).map(indented));
            lines.extend(entry_lines(fields, NESTED));
        }
        lines.extend(comments_of(Owner::Item(entries.len())).map(indented));
        lines.extend(on_the_first_line.map(indented));
        Some(Lines {
            lines,
            after_the_list: self.lines[list.closes_on + 1..].to_vec(),
            ending: self.ending,
        })
    }

    pub fn entries(&self) -> Vec<Range<usize>> {
        let Some(list) = self.lines.iter().position(|line| starts(line, STAGES)) else {
            return Vec::new();
        };
        let after = list + 1..self.lines.len();
        let Some(first) = after.clone().find(|at| is_item(&self.lines[*at])) else {
            return Vec::new();
        };
        let indent = indent_of(&self.lines[first]);
        let end = after
            .clone()
            .skip_while(|at| *at <= first)
            .find(|at| self.ends_the_list(*at, indent))
            .unwrap_or(self.lines.len());
        let mut starts: Vec<usize> = (first..end)
            .filter(|at| is_item(&self.lines[*at]) && indent_of(&self.lines[*at]) == indent)
            .collect();
        starts.push(end);
        starts.windows(2).map(|pair| pair[0]..pair[1]).collect()
    }

    fn ends_the_list(&self, at: usize, indent: usize) -> bool {
        let line = &self.lines[at];
        let is_outside = indent_of(line) < indent;
        let is_a_field_next_to_the_list = indent_of(line) == indent && !is_item(line);
        !is_blank(line) && (is_outside || (is_a_field_next_to_the_list && !is_comment(line)))
    }

    fn with_its_comments(&self, entry: &Range<usize>) -> Range<usize> {
        let is_above = |at: &usize| is_comment(&self.lines[*at]);
        let first = (0..entry.start).rev().take_while(is_above).last();
        let is_its_own =
            |at: &usize| !is_blank(&self.lines[*at]) && !self.is_above_the_next(*at, entry);
        let last = entry.clone().rev().find(is_its_own);
        first.unwrap_or(entry.start)..last.unwrap_or(entry.start) + 1
    }

    fn is_above_the_next(&self, at: usize, entry: &Range<usize>) -> bool {
        let indent = indent_of(&self.lines[entry.start]);
        (at..entry.end)
            .all(|at| is_comment(&self.lines[at]) && indent_of(&self.lines[at]) == indent)
    }

    pub fn add_entry(&mut self, at: usize, fields: &[(&str, FieldValue)]) {
        let entries = self.entries();
        let Some(first) = entries.first() else {
            return;
        };
        let indent = indent_of(&self.lines[first.start]);
        let place = match entries.get(at) {
            Some(entry) => self.with_its_comments(entry).start,
            None => self.with_its_comments(&entries[entries.len() - 1]).end,
        };
        self.lines.splice(place..place, entry_lines(fields, indent));
    }

    pub fn remove_entry(&mut self, at: usize) -> Vec<String> {
        match self.entries().get(at) {
            Some(entry) => self.lines.drain(self.with_its_comments(entry)).collect(),
            None => Vec::new(),
        }
    }

    pub fn move_entry(&mut self, from: usize, to: usize) {
        let moved = self.remove_entry(from);
        let entries = self.entries();
        let place = match (entries.get(to), entries.last()) {
            (Some(entry), _) => self.with_its_comments(entry).start,
            (None, Some(last)) => self.with_its_comments(last).end,
            (None, None) => return,
        };
        self.lines.splice(place..place, moved);
    }

    pub fn write_entry_again(&mut self, at: usize, fields: &[(&str, FieldValue)]) {
        if let Some(entry) = self.entries().get(at) {
            let indent = indent_of(&self.lines[entry.start]);
            let end = self.with_its_comments(entry).end;
            self.lines
                .splice(entry.start..end, entry_lines(fields, indent));
        }
    }

    pub fn set_in_entry(&mut self, at: usize, name: &str, value: Option<FieldValue>) {
        if let Some(entry) = self.entries().get(at) {
            let place = Place {
                first: entry.start,
                end: self.with_its_comments(entry).end,
                indent: indent_of(&self.lines[entry.start]) + ITEM.len(),
            };
            self.set(place, name, value);
        }
    }

    pub fn set_above_the_stages(&mut self, name: &str, value: Option<FieldValue>) {
        let stages = self.lines.iter().position(|line| starts(line, STAGES));
        let place = Place {
            first: 0,
            end: stages.unwrap_or(self.lines.len()),
            indent: 0,
        };
        self.set(place, name, value);
    }

    fn set(&mut self, place: Place, name: &str, value: Option<FieldValue>) {
        match (self.field(place, name), value) {
            (None, None) => {}
            (Some(old), None) => {
                self.lines.drain(old);
            }
            (None, Some(value)) => {
                let lines = field_lines(name, &value, place.indent);
                self.lines.splice(place.end..place.end, lines);
            }
            (Some(old), Some(FieldValue::Block(fields))) if old.len() > 1 => {
                self.set_in_block(old, fields);
            }
            (Some(old), Some(FieldValue::Names(names))) if old.len() > 1 => {
                self.set_names(old, &names);
            }
            (Some(old), Some(value)) => self.write_field_again(old, name, &value, place.indent),
        }
    }

    fn set_in_block(&mut self, block: Range<usize>, fields: Vec<(&str, Option<FieldValue>)>) {
        let mut inside = Place {
            first: block.start + 1,
            end: block.end,
            indent: indent_of(&self.lines[block.start + 1]),
        };
        for (name, value) in fields {
            let count = self.lines.len();
            self.set(inside, name, value);
            inside.end = inside.end + self.lines.len() - count;
        }
    }

    fn set_names(&mut self, list: Range<usize>, names: &[String]) {
        let Some(item) = list.clone().rev().find(|at| is_item(&self.lines[*at])) else {
            return;
        };
        let indent = indent_of(&self.lines[item]);
        let written: Vec<&str> = list
            .clone()
            .filter_map(|at| item_name(&self.lines[at]))
            .collect();
        let added: Vec<String> = names
            .iter()
            .filter(|name| !written.contains(&name.as_str()))
            .map(|name| format!("{}{ITEM}{name}", spaces(indent)))
            .collect();
        self.lines.splice(item + 1..item + 1, added);
        for at in list.rev() {
            let is_gone = |name: &str| !names.iter().any(|kept| kept == name);
            if item_name(&self.lines[at]).is_some_and(is_gone) {
                self.lines.remove(at);
            }
        }
    }

    fn write_field_again(
        &mut self,
        old: Range<usize>,
        name: &str,
        value: &FieldValue,
        indent: usize,
    ) {
        let was = &self.lines[old.start];
        let mut lines = field_lines(name, value, indent);
        if old.len() == 1 && lines.len() == 1 {
            lines[0].push_str(comment_after(was));
        }
        if is_item(was) {
            lines[0].replace_range(indent - ITEM.len()..indent, ITEM);
        }
        self.lines.splice(old, lines);
    }

    fn field(&self, place: Place, name: &str) -> Option<Range<usize>> {
        let is_the_field = |at: &usize| {
            let line = self.lines[*at].as_str();
            let own = match *at == place.first && is_item(line) {
                true => line.trim_start().strip_prefix(ITEM),
                false => (indent_of(line) == place.indent).then(|| line.trim_start()),
            };
            own.is_some_and(|own| starts(own, name))
        };
        let first = (place.first..place.end).find(is_the_field)?;
        let is_inside = |at: &usize| {
            let line = &self.lines[*at];
            is_blank(line) || indent_of(line) > place.indent
        };
        let last = (first + 1..place.end)
            .take_while(is_inside)
            .filter(|at| !is_blank(&self.lines[*at]))
            .last();
        Some(first..last.unwrap_or(first) + 1)
    }
}

fn entry_lines(fields: &[(&str, FieldValue)], indent: usize) -> Vec<String> {
    let mut lines: Vec<String> = fields
        .iter()
        .flat_map(|(name, value)| field_lines(name, value, indent + ITEM.len()))
        .collect();
    if let Some(first) = lines.first_mut() {
        first.replace_range(indent..indent + ITEM.len(), ITEM);
    }
    lines
}

fn field_lines(name: &str, value: &FieldValue, indent: usize) -> Vec<String> {
    let start = spaces(indent);
    let inside = indent + NESTED;
    match value {
        FieldValue::Line(line) => vec![format!("{start}{name}: {}", quoted_if_needed(line))],
        FieldValue::Number(number) => vec![format!("{start}{name}: {number}")],
        FieldValue::Names(names) => {
            let names: Vec<String> = names.iter().map(|name| quoted_if_needed(name)).collect();
            vec![format!("{start}{name}: [{}]", names.join(", "))]
        }
        FieldValue::Text(text) => std::iter::once(format!("{start}{name}: |"))
            .chain(text.lines().map(|line| indented(line, inside)))
            .collect(),
        FieldValue::Block(fields) => std::iter::once(format!("{start}{name}:"))
            .chain(fields.iter().flat_map(|(name, value)| {
                let lines = value.as_ref().map(|value| field_lines(name, value, inside));
                lines.unwrap_or_default()
            }))
            .collect(),
    }
}

fn quoted_if_needed(line: &str) -> String {
    match value_of(&format!("line: {line}")) {
        Some(read) if read["line"] == line => line.to_string(),
        _ => Value::from(line).to_string(),
    }
}

fn comment_after(line: &str) -> &str {
    let whole = value_of(line);
    line.match_indices(COMMENT)
        .map(|(at, _)| at)
        .find(|at| value_of(&line[..*at]) == whole)
        .map_or("", |at| &line[line[..at].trim_end().len()..])
}

fn value_of(line: &str) -> Option<Value> {
    yaml::parse(Path::new(""), line).ok()
}

fn item_name(line: &str) -> Option<&str> {
    let item = line.trim_start().strip_prefix(ITEM)?;
    let name = item.split(COMMENT).next().unwrap_or_default();
    Some(name.trim().trim_matches(['"', '\'']))
}

fn indented(line: &str, indent: usize) -> String {
    match is_blank(line) {
        true => String::new(),
        false => format!("{}{line}", spaces(indent)),
    }
}

fn spaces(count: usize) -> String {
    " ".repeat(count)
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

fn is_item(line: &str) -> bool {
    line.trim_start().starts_with(ITEM)
}

fn starts(line: &str, field: &str) -> bool {
    line.strip_prefix(field)
        .is_some_and(|rest| rest.trim_start().starts_with(':'))
}
