use std::path::{Path, PathBuf};

use toml::{Table, Value};

use super::named::{self, Named, Unreadable};

const INCLUDE: &str = "include";
const PATH: &str = "path";

pub struct CargoConfig(Table);

impl CargoConfig {
    pub fn of(text: &str) -> Result<CargoConfig, Unreadable> {
        text.parse().map(CargoConfig).map_err(|_| Unreadable)
    }

    pub fn includes(&self) -> Result<Vec<PathBuf>, Unreadable> {
        match self.0.get(INCLUDE) {
            None => Ok(Vec::new()),
            Some(Value::Array(entries)) => entries.iter().map(included_path).collect(),
            Some(entry) => included_path(entry).map(|path| vec![path]),
        }
    }

    pub fn named(&self, base: &Path) -> Vec<Named> {
        named::cargo::read(&self.0, base)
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

    fn includes(text: &str) -> Result<Vec<PathBuf>, Unreadable> {
        CargoConfig::of(text)?.includes()
    }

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
