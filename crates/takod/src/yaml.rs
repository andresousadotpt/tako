use std::path::Path;

use serde::de::DeserializeOwned;
use serde_saphyr::{Budget, Options};
pub use tako_protocol::note::{Frontmatter, split_frontmatter};
use tako_protocol::storage::FileError;

pub const MAX_YAML_BYTES: usize = 1024 * 1024;
pub const MAX_DEPTH: usize = 64;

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
