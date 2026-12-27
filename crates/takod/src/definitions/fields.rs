use std::path::Path;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use tako_protocol::storage::FileError;

use crate::yaml::{self, file_error};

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
        self.check_names_in(&fields, None, known, in_a)?;
        Ok(fields)
    }

    pub fn check_names_in(
        &self,
        fields: &Map<String, Value>,
        parent: Option<&str>,
        known: &[&str],
        in_a: &str,
    ) -> Result<(), FileError> {
        match fields.keys().find(|field| !known.contains(&field.as_str())) {
            None => Ok(()),
            Some(field) => Err(self.error_at(parent, field, unknown_field(field, known, in_a))),
        }
    }

    pub fn error_at(&self, parent: Option<&str>, field: &str, message: String) -> FileError {
        FileError {
            line: self.line_of(parent, field),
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

    fn line_of(&self, parent: Option<&str>, field: &str) -> Option<u64> {
        let mut lines = self.yaml.lines().enumerate();
        if let Some(parent) = parent {
            lines.find(|(_, line)| starts_field(line, parent))?;
            return lines
                .find(|(_, line)| starts_field(line.trim_start(), field))
                .map(|(index, _)| line_number(index))
                .or_else(|| self.line_of(None, parent));
        }
        lines
            .find(|(_, line)| starts_field(line, field))
            .map(|(index, _)| line_number(index))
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

fn unknown_field(field: &str, known: &[&str], in_a: &str) -> String {
    let says = format!("{field:?} isn't a field of {in_a}.");
    match tako_search::rank(field, known, 1).first() {
        Some(close) => format!("{says} Did you mean {:?}?", known[close.index]),
        None => format!("{says} If the file needs a newer tako, update tako."),
    }
}
