use std::fmt;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde_saphyr::{Budget, Options};
use tako_protocol::storage::FileError;

pub const MAX_YAML_BYTES: usize = 1024 * 1024;
pub const MAX_DEPTH: usize = 64;

const BYTE_ORDER_MARK: char = '\u{feff}';
const MARKER: &str = "---";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frontmatter<'a> {
    pub yaml: Option<&'a str>,
    pub body: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnclosedFrontmatter;

impl fmt::Display for UnclosedFrontmatter {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("The frontmatter starts with --- but has no closing --- line.")
    }
}

impl std::error::Error for UnclosedFrontmatter {}

pub fn split_frontmatter(text: &str) -> Result<Frontmatter<'_>, UnclosedFrontmatter> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let Some(after_opening) = after_marker_line(text) else {
        return Ok(Frontmatter {
            yaml: None,
            body: text,
        });
    };
    let mut yaml_length = 0;
    for line in after_opening.split_inclusive('\n') {
        if is_marker(line) {
            return Ok(Frontmatter {
                yaml: Some(&after_opening[..yaml_length]),
                body: &after_opening[yaml_length + line.len()..],
            });
        }
        yaml_length += line.len();
    }
    Err(UnclosedFrontmatter)
}

fn after_marker_line(text: &str) -> Option<&str> {
    let first_line = text.split_inclusive('\n').next()?;
    is_marker(first_line).then(|| &text[first_line.len()..])
}

fn is_marker(line: &str) -> bool {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    line == MARKER
}

pub fn parse<T: DeserializeOwned>(path: &Path, text: &str) -> Result<T, FileError> {
    if text.len() > MAX_YAML_BYTES {
        return Err(file_error(
            path,
            format!("The file is over {MAX_YAML_BYTES} bytes."),
        ));
    }
    serde_saphyr::from_str_with_options(text, options()).map_err(|error| FileError {
        path: path.to_path_buf(),
        line: error.location().map(|location| location.line()),
        column: error.location().map(|location| location.column()),
        message: error.to_string(),
    })
}

pub fn file_error(path: &Path, message: impl Into<String>) -> FileError {
    FileError {
        path: path.to_path_buf(),
        line: None,
        column: None,
        message: message.into(),
    }
}

fn options() -> Options {
    let mut budget = Budget::default();
    budget.max_depth = MAX_DEPTH;
    let mut options = Options::default();
    options.budget = Some(budget);
    options
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn split(text: &str) -> Frontmatter<'_> {
        split_frontmatter(text).unwrap()
    }

    #[test]
    fn a_file_with_no_marker_has_no_frontmatter() {
        let text = "# Notes\n---\nmore\n";
        assert_eq!(
            split(text),
            Frontmatter {
                yaml: None,
                body: text
            }
        );
    }

    #[test]
    fn splits_on_the_two_marker_lines() {
        let text = "---\ntitle: Retry\n---\n# Body\n";
        assert_eq!(
            split(text),
            Frontmatter {
                yaml: Some("title: Retry\n"),
                body: "# Body\n"
            }
        );
    }

    #[test]
    fn one_marker_is_an_error() {
        assert_eq!(
            split_frontmatter("---\ntitle: Retry\n"),
            Err(UnclosedFrontmatter)
        );
        assert_eq!(split_frontmatter("---"), Err(UnclosedFrontmatter));
    }

    #[test]
    fn takes_crlf_line_ends() {
        let text = "---\r\ntitle: Retry\r\n---\r\nBody\r\n";
        assert_eq!(
            split(text),
            Frontmatter {
                yaml: Some("title: Retry\r\n"),
                body: "Body\r\n"
            }
        );
    }

    #[test]
    fn drops_a_byte_order_mark() {
        let text = "\u{feff}---\ntitle: Retry\n---\nBody\n";
        assert_eq!(split(text).yaml, Some("title: Retry\n"));
    }

    #[test]
    fn a_marker_inside_the_body_stays_in_the_body() {
        let text = "---\ntitle: Retry\n---\nabove\n---\nbelow\n";
        assert_eq!(split(text).body, "above\n---\nbelow\n");
    }

    #[test]
    fn a_marker_with_more_text_is_not_a_marker() {
        let text = "--- \ntitle: Retry\n";
        assert_eq!(split(text).yaml, None);
    }

    #[test]
    fn empty_frontmatter_is_empty_yaml() {
        assert_eq!(split("---\n---\nBody\n").yaml, Some(""));
    }

    #[test]
    fn parses_yaml() {
        let value: Value = parse(Path::new("a.yaml"), "notify:\n  sound: true\n").unwrap();
        assert_eq!(value, json!({"notify": {"sound": true}}));
    }

    #[test]
    fn an_error_has_the_path_line_and_column() {
        let error = parse::<Value>(Path::new("settings.yaml"), "a: 1\nb: [1,\n").unwrap_err();
        assert_eq!(error.path, Path::new("settings.yaml"));
        assert!(error.line.is_some_and(|line| line >= 2));
        assert!(error.column.is_some());
        assert!(!error.message.is_empty());
    }

    #[test]
    fn refuses_a_file_over_the_limit() {
        let text = format!("a: \"{}\"\n", "x".repeat(MAX_YAML_BYTES));
        let error = parse::<Value>(Path::new("big.yaml"), &text).unwrap_err();
        assert_eq!(error.line, None);
    }

    #[test]
    fn refuses_nesting_over_the_depth_limit() {
        let text = format!("{}{}", "[".repeat(MAX_DEPTH + 1), "]".repeat(MAX_DEPTH + 1));
        assert!(parse::<Value>(Path::new("deep.yaml"), &text).is_err());
    }
}
