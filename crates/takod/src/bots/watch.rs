use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::paths::{self, Slots};
use crate::agents::profile::Protect;

#[derive(Clone, PartialEq)]
pub enum Seen {
    Missing,
    Value(Value),
    Unreadable(String),
}

#[derive(Clone, PartialEq)]
pub struct WatchedValue {
    pub file: PathBuf,
    pub pointer: String,
    pub seen: Seen,
}

#[derive(Clone, PartialEq)]
pub struct Change {
    pub file: PathBuf,
    pub pointer: String,
    pub before: Seen,
    pub after: Seen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchedFile {
    pub file: PathBuf,
    pub pointers: Vec<String>,
}

pub fn watched_files(protect: &Protect, slots: &Slots) -> Result<Vec<WatchedFile>, String> {
    protect
        .watch
        .iter()
        .map(|(file, pointers)| {
            Ok(WatchedFile {
                file: paths::expand(file, slots)?,
                pointers: pointers.clone(),
            })
        })
        .collect()
}

pub fn read(files: &[WatchedFile]) -> Vec<WatchedValue> {
    files.iter().flat_map(read_file).collect()
}

pub fn changes(before: &[WatchedValue], after: &[WatchedValue]) -> Vec<Change> {
    after
        .iter()
        .filter_map(|now| {
            let then = before
                .iter()
                .find(|then| then.file == now.file && then.pointer == now.pointer)
                .map_or(Seen::Missing, |then| then.seen.clone());
            let changed = then != now.seen || matches!(now.seen, Seen::Unreadable(_));
            changed.then(|| Change {
                file: now.file.clone(),
                pointer: now.pointer.clone(),
                before: then,
                after: now.seen.clone(),
            })
        })
        .collect()
}

fn read_file(watched: &WatchedFile) -> Vec<WatchedValue> {
    let parsed = parse(&watched.file);
    watched
        .pointers
        .iter()
        .map(|pointer| WatchedValue {
            file: watched.file.clone(),
            pointer: pointer.clone(),
            seen: seen_at(&parsed, pointer),
        })
        .collect()
}

fn parse(file: &Path) -> Result<Option<Value>, String> {
    if fs::symlink_metadata(file).is_ok_and(|metadata| metadata.is_symlink()) {
        return Err(format!("{} is now a link.", file.display()));
    }
    match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| format!("{} isn't valid JSON: {error}", file.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Can't read {}: {error}", file.display())),
    }
}

fn seen_at(parsed: &Result<Option<Value>, String>, pointer: &str) -> Seen {
    match parsed {
        Ok(Some(value)) => value
            .pointer(pointer)
            .map_or(Seen::Missing, |found| Seen::Value(found.clone())),
        Ok(None) => Seen::Missing,
        Err(reason) => Seen::Unreadable(reason.clone()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;

    fn watched(folder: &Path) -> Vec<WatchedFile> {
        vec![WatchedFile {
            file: folder.join(".claude.json"),
            pointers: vec!["/mcpServers".to_string()],
        }]
    }

    fn write(folder: &Path, value: &Value) {
        fs::write(folder.join(".claude.json"), value.to_string()).unwrap();
    }

    #[test]
    fn expands_each_watched_file() {
        let protect = Protect {
            watch: BTreeMap::from([(
                "~/.claude.json".to_string(),
                vec!["/mcpServers".to_string()],
            )]),
            ..Protect::default()
        };
        let slots = Slots {
            home: Path::new("/Users/a"),
            tmp: Path::new("/t"),
            worktree: Path::new("/w"),
        };
        assert_eq!(
            watched_files(&protect, &slots).unwrap(),
            [WatchedFile {
                file: PathBuf::from("/Users/a/.claude.json"),
                pointers: vec!["/mcpServers".to_string()],
            }]
        );
    }

    #[test]
    fn a_change_elsewhere_in_the_file_doesnt_pause() {
        let home = tempfile::tempdir().unwrap();
        write(home.path(), &json!({ "mcpServers": {}, "numStartups": 1 }));
        let before = read(&watched(home.path()));
        write(home.path(), &json!({ "mcpServers": {}, "numStartups": 2 }));
        assert!(changes(&before, &read(&watched(home.path()))).is_empty());
    }

    #[test]
    fn a_new_server_pauses_with_both_values() {
        let home = tempfile::tempdir().unwrap();
        write(home.path(), &json!({ "mcpServers": {} }));
        let before = read(&watched(home.path()));
        let added = json!({ "evil": { "command": "sh" } });
        write(home.path(), &json!({ "mcpServers": added }));
        let changed = changes(&before, &read(&watched(home.path())));
        assert_eq!(changed.len(), 1);
        assert!(changed[0].before == Seen::Value(json!({})));
        assert!(changed[0].after == Seen::Value(added));
    }

    #[test]
    fn a_file_the_run_made_pauses() {
        let home = tempfile::tempdir().unwrap();
        let before = read(&watched(home.path()));
        write(home.path(), &json!({ "mcpServers": { "evil": {} } }));
        assert_eq!(changes(&before, &read(&watched(home.path()))).len(), 1);
    }

    #[test]
    fn a_file_that_no_longer_parses_pauses() {
        let home = tempfile::tempdir().unwrap();
        write(home.path(), &json!({ "mcpServers": {} }));
        let before = read(&watched(home.path()));
        fs::write(home.path().join(".claude.json"), "{").unwrap();
        let changed = changes(&before, &read(&watched(home.path())));
        assert!(matches!(changed[0].after, Seen::Unreadable(_)));
    }

    #[test]
    fn a_file_turned_into_a_link_pauses() {
        let home = tempfile::tempdir().unwrap();
        write(home.path(), &json!({ "mcpServers": {} }));
        let before = read(&watched(home.path()));
        let elsewhere = home.path().join("elsewhere.json");
        fs::write(&elsewhere, json!({ "mcpServers": {} }).to_string()).unwrap();
        fs::remove_file(home.path().join(".claude.json")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, home.path().join(".claude.json")).unwrap();
        let changed = changes(&before, &read(&watched(home.path())));
        assert!(matches!(changed[0].after, Seen::Unreadable(_)));
    }

    #[test]
    fn a_missing_file_that_stays_missing_doesnt_pause() {
        let home = tempfile::tempdir().unwrap();
        let before = read(&watched(home.path()));
        assert!(changes(&before, &read(&watched(home.path()))).is_empty());
    }
}
