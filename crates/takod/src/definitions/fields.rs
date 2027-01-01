use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use tako_protocol::storage::FileError;

use super::name;
use crate::yaml::{self, file_error};

pub const MODEL_FIELDS: [&str; 3] = ["agent", "name", "effort"];

const ITEM: &str = "- ";

pub struct Fields<'a> {
    path: &'a Path,
    yaml: String,
}

impl<'a> Fields<'a> {
    pub fn of_yaml(path: &'a Path, text: &str) -> Fields<'a> {
        Fields {
            path,
            yaml: text.to_string(),
        }
    }

    pub fn of_frontmatter(path: &'a Path, frontmatter: &str) -> Fields<'a> {
        Fields {
            path,
            yaml: with_a_line_for_the_opening_marker(frontmatter),
        }
    }

    pub fn parse<T: DeserializeOwned>(&self) -> Result<T, FileError> {
        yaml::parse(self.path, &self.yaml)
    }

    pub fn check_names(&self, known: &[&str], in_a: &str) -> Result<Map<String, Value>, FileError> {
        let Value::Object(fields) = self.parse::<Value>()? else {
            return Err(file_error(
                self.path,
                format!("This isn't {in_a}. It needs fields, like name: my-name."),
            ));
        };
        self.check_names_in(&fields, &[], known, in_a)?;
        Ok(fields)
    }

    pub fn check_names_in(
        &self,
        fields: &Map<String, Value>,
        parents: &[&str],
        known: &[&str],
        in_a: &str,
    ) -> Result<(), FileError> {
        match fields.keys().find(|field| !known.contains(&field.as_str())) {
            None => Ok(()),
            Some(field) => {
                let path = [parents, &[field]].concat();
                Err(self.error_in(&path, unknown_field(field, known, in_a)))
            }
        }
    }

    pub fn check_has_name(&self, values: &Map<String, Value>, what: &str) -> Result<(), FileError> {
        if values.contains_key("name") {
            return Ok(());
        }
        let name = name::of_file(self.path);
        let message = format!("The {what} needs a name, like name: {name}.");
        Err(file_error(self.path, message))
    }

    pub fn check_block(
        &self,
        values: &Map<String, Value>,
        name: &str,
        known: &[&str],
        in_a: &str,
    ) -> Result<(), FileError> {
        match values.get(name) {
            None => Ok(()),
            Some(Value::Object(block)) => self.check_names_in(block, &[name], known, in_a),
            Some(_) => {
                let message = format!("{name} must be a block with {}.", one_of(known));
                Err(self.error_at(None, name, message))
            }
        }
    }

    pub fn error_in_item(
        &self,
        list: &str,
        index: usize,
        field: &str,
        message: String,
    ) -> FileError {
        FileError {
            line: self
                .line_in_item(list, index, field)
                .or_else(|| self.line_of(&[list])),
            ..file_error(self.path, message)
        }
    }

    pub fn error_at(&self, parent: Option<&str>, field: &str, message: String) -> FileError {
        let path: Vec<&str> = parent.into_iter().chain([field]).collect();
        self.error_in(&path, message)
    }

    pub fn error_in(&self, path: &[&str], message: String) -> FileError {
        FileError {
            line: self.line_of(path),
            ..file_error(self.path, message)
        }
    }

    pub fn error_at_text(&self, text: &str, message: String) -> FileError {
        let line = self.yaml.lines().position(|line| line.contains(text));
        FileError {
            line: line.map(line_number),
            ..file_error(self.path, message)
        }
    }

    fn line_of(&self, path: &[&str]) -> Option<u64> {
        let (first, inner) = path.split_first()?;
        let mut lines = self.yaml.lines().enumerate();
        let mut line_with = |is_it: &dyn Fn(&str) -> bool| {
            let (index, _) = lines.find(|(_, line)| is_it(line))?;
            Some(line_number(index))
        };
        let mut deepest = line_with(&|line| starts_field(line, first))?;
        for field in inner {
            match line_with(&|line| starts_field(line.trim_start(), field)) {
                Some(line) => deepest = line,
                None => break,
            }
        }
        Some(deepest)
    }

    fn line_in_item(&self, list: &str, index: usize, field: &str) -> Option<u64> {
        let lines: Vec<&str> = self.yaml.lines().collect();
        let start = lines.iter().position(|line| starts_field(line, list))? + 1;
        let is_item = |line: &str| line.trim_start().starts_with(ITEM);
        let indent = indent_of(lines[start..].iter().find(|line| is_item(line))?);
        let mut items = (start..lines.len())
            .filter(|at| is_item(lines[*at]) && indent_of(lines[*at]) == indent)
            .skip(index);
        let first = items.next()?;
        let end = items.next().unwrap_or(lines.len());
        let own_line = |line: &&str| {
            let line = line.trim_start();
            starts_field(line.strip_prefix(ITEM).unwrap_or(line).trim_start(), field)
        };
        let inside = |line: &&str| !field.is_empty() && line.contains(&format!("{field}:"));
        let own = &lines[first..end];
        let at = own
            .iter()
            .position(own_line)
            .or_else(|| own.iter().position(inside))
            .unwrap_or_default();
        Some(line_number(first + at))
    }
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

pub fn one_of(words: &[&str]) -> String {
    match words {
        [rest @ .., last] if !rest.is_empty() => format!("{}, or {last}", rest.join(", ")),
        _ => words.concat(),
    }
}

fn with_a_line_for_the_opening_marker(frontmatter: &str) -> String {
    format!("\n{frontmatter}")
}

fn line_number(index: usize) -> u64 {
    index as u64 + 1
}

fn starts_field(line: &str, field: &str) -> bool {
    line.strip_prefix(field)
        .is_some_and(|rest| rest.trim_start().starts_with(':'))
}

pub fn unknown_field(field: &str, known: &[&str], in_a: &str) -> String {
    let says = format!("{field:?} isn't a field of {in_a}.");
    match closest(field, known) {
        Some(close) => format!("{says} Did you mean {close:?}?"),
        None => format!("{says} If the file needs a newer tako, update tako."),
    }
}

fn closest<'a>(field: &str, known: &[&'a str]) -> Option<&'a str> {
    let with_letters_missing = tako_search::rank(field, known, 1);
    let with_letters_added = |name: &&&str| !tako_search::rank(name, &[field], 1).is_empty();
    match with_letters_missing.first() {
        Some(close) => Some(known[close.index]),
        None => known.iter().find(with_letters_added).copied(),
    }
}
