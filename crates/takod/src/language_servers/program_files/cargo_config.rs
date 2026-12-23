use std::path::PathBuf;

use toml::{Table, Value};

const INCLUDE: &str = "include";
const PATH: &str = "path";

#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable;

pub fn includes(text: &str) -> Result<Vec<PathBuf>, Unreadable> {
    let config: Table = text.parse().map_err(|_| Unreadable)?;
    match config.get(INCLUDE) {
        None => Ok(Vec::new()),
        Some(Value::Array(entries)) => entries.iter().map(included_path).collect(),
        Some(entry) => included_path(entry).map(|path| vec![path]),
    }
}

fn included_path(entry: &Value) -> Result<PathBuf, Unreadable> {
    let path = match entry {
        Value::Table(table) => table.get(PATH).ok_or(Unreadable)?,
        entry => entry,
    };
    path.as_str().map(PathBuf::from).ok_or(Unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Result<Vec<PathBuf>, Unreadable> {
        Ok(names.iter().map(PathBuf::from).collect())
    }

    #[test]
    fn a_config_can_include_files_in_three_forms() {
        assert_eq!(includes("[build]\njobs = 1\n"), paths(&[]));
        assert_eq!(includes("include = 'a.toml'"), paths(&["a.toml"]));
        let list = "include = ['a.toml', { path = 'b.toml', optional = true }]";
        assert_eq!(includes(list), paths(&["a.toml", "b.toml"]));
    }

    #[test]
    fn a_config_tako_cant_read_is_an_error() {
        for text in ["[build", "include = 1", "include = [{ optional = true }]"] {
            assert_eq!(includes(text), Err(Unreadable), "{text}");
        }
    }
}
