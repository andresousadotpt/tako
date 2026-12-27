mod edit;
mod keys;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use tako_protocol::storage::{FileError, KeyPath, SettingsGetResult, SettingsSetParams};

use crate::atomic;
use crate::yaml;

pub use edit::{EditError, set_value};
pub use keys::{file_value, merge_keys};

#[derive(Debug, Clone, PartialEq)]
pub enum Reload {
    Unchanged,
    Changed(Vec<KeyPath>),
    Failed(FileError),
}

#[derive(Debug)]
pub enum SetError {
    Broken(FileError),
    Conflict { file_value: Value },
    Edit(EditError),
    Write(io::Error),
}

pub struct SettingsStore {
    path: PathBuf,
    bytes: Option<Vec<u8>>,
    values: Value,
    error: Option<FileError>,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> SettingsStore {
        SettingsStore {
            path,
            bytes: None,
            values: Value::Object(Map::new()),
            error: None,
        }
    }

    pub fn snapshot(&self) -> SettingsGetResult {
        SettingsGetResult {
            values: self.values.clone(),
            error: self.error.clone(),
        }
    }

    pub fn reload(&mut self) -> Reload {
        let bytes = match read_settings(&self.path) {
            Ok(bytes) => bytes,
            Err(error) => return self.fail(yaml::file_error(&self.path, error.to_string())),
        };
        if self.bytes.as_ref() == Some(&bytes) {
            return Reload::Unchanged;
        }
        let parsed = parse_settings(&self.path, &bytes);
        self.bytes = Some(bytes);
        match parsed {
            Ok(values) => self.swap_in(values),
            Err(error) => self.fail(error),
        }
    }

    pub fn write(&mut self, change: &SettingsSetParams) -> Result<Vec<KeyPath>, SetError> {
        self.write_together(std::slice::from_ref(change))
    }

    pub fn write_together(
        &mut self,
        changes: &[SettingsSetParams],
    ) -> Result<Vec<KeyPath>, SetError> {
        if let Some(error) = &self.error {
            return Err(SetError::Broken(error.clone()));
        }
        let mut text = self.text();
        let mut values = self.values.clone();
        for change in changes {
            let file_value = keys::file_value(&values, &change.key);
            if file_value != change.shown {
                return Err(SetError::Conflict { file_value });
            }
            (text, values) = self.edit(&text, change)?;
        }
        atomic::replace_file(&self.path, text.as_bytes()).map_err(SetError::Write)?;
        let changed = keys::changed_keys(&self.values, &values);
        self.bytes = Some(text.into_bytes());
        self.values = values;
        Ok(changed)
    }

    fn text(&self) -> String {
        let bytes = self.bytes.as_deref().unwrap_or_default();
        String::from_utf8_lossy(bytes).into_owned()
    }

    fn edit(&self, text: &str, change: &SettingsSetParams) -> Result<(String, Value), SetError> {
        let edited = edit::set_value(text, &change.key, &change.value).map_err(SetError::Edit)?;
        let values = parse_settings(&self.path, edited.as_bytes()).map_err(SetError::Broken)?;
        if keys::file_value(&values, &change.key) == change.value {
            Ok((edited, values))
        } else {
            Err(SetError::Edit(EditError::Unreadable(
                "The edit didn't hold the new value.".to_string(),
            )))
        }
    }

    fn swap_in(&mut self, values: Value) -> Reload {
        let changed = keys::changed_keys(&self.values, &values);
        let was_broken = self.error.take().is_some();
        self.values = values;
        if changed.is_empty() && !was_broken {
            Reload::Unchanged
        } else {
            Reload::Changed(changed)
        }
    }

    fn fail(&mut self, error: FileError) -> Reload {
        self.error = Some(error.clone());
        Reload::Failed(error)
    }
}

fn read_settings(path: &Path) -> io::Result<Vec<u8>> {
    match fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        read => read,
    }
}

pub fn parse_settings(path: &Path, bytes: &[u8]) -> Result<Value, FileError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| yaml::file_error(path, "The file isn't UTF-8 text."))?;
    match yaml::parse::<Value>(path, text)? {
        Value::Null => Ok(Value::Object(Map::new())),
        Value::Object(fields) => Ok(Value::Object(fields)),
        _ => Err(yaml::file_error(
            path,
            "settings.yaml must hold keys, like appearance: dark.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const COMMENTED: &str = "# My settings\nappearance: system   # follows macOS\nnotify:\n    bot_stuck: notification\n";

    fn key(parts: &[&str]) -> KeyPath {
        parts.iter().map(|part| part.to_string()).collect()
    }

    fn store_with(text: &str) -> (tempfile::TempDir, SettingsStore) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.yaml");
        fs::write(&path, text).unwrap();
        let mut store = SettingsStore::new(path);
        store.reload();
        (folder, store)
    }

    fn change(parts: &[&str], value: Value, shown: Value) -> SettingsSetParams {
        SettingsSetParams {
            key: key(parts),
            value,
            shown,
        }
    }

    #[test]
    fn reads_the_file() {
        let (_folder, store) = store_with(COMMENTED);
        let snapshot = store.snapshot();
        assert_eq!(
            snapshot.values["notify"]["bot_stuck"],
            json!("notification")
        );
        assert_eq!(snapshot.error, None);
    }

    #[test]
    fn a_file_with_only_comments_has_no_settings() {
        let (_folder, store) = store_with("# only a link\n");
        assert_eq!(store.snapshot().values, json!({}));
    }

    #[test]
    fn a_bare_off_is_false_for_the_app() {
        let (_folder, store) = store_with("open_from_any_app: off\n");
        assert_eq!(store.snapshot().values, json!({"open_from_any_app": false}));
    }

    #[test]
    fn a_missing_file_has_no_settings() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = SettingsStore::new(folder.path().join("settings.yaml"));
        assert_eq!(store.reload(), Reload::Unchanged);
        assert_eq!(store.snapshot().values, json!({}));
    }

    #[test]
    fn the_same_bytes_are_unchanged() {
        let (_folder, mut store) = store_with(COMMENTED);
        assert_eq!(store.reload(), Reload::Unchanged);
    }

    #[test]
    fn a_hand_edit_reports_the_changed_keys() {
        let (_folder, mut store) = store_with(COMMENTED);
        fs::write(&store.path, COMMENTED.replace("system", "dark")).unwrap();
        assert_eq!(store.reload(), Reload::Changed(vec![key(&["appearance"])]));
        assert_eq!(store.snapshot().values["appearance"], json!("dark"));
    }

    #[test]
    fn a_broken_file_keeps_the_last_good_settings() {
        let (_folder, mut store) = store_with(COMMENTED);
        fs::write(&store.path, "appearance: [dark\n").unwrap();
        assert!(matches!(store.reload(), Reload::Failed(_)));
        let snapshot = store.snapshot();
        assert_eq!(snapshot.values["appearance"], json!("system"));
        assert!(snapshot.error.is_some());
    }

    #[test]
    fn a_fixed_file_clears_the_error() {
        let (_folder, mut store) = store_with(COMMENTED);
        fs::write(&store.path, "appearance: [dark\n").unwrap();
        store.reload();
        fs::write(&store.path, COMMENTED).unwrap();
        assert_eq!(store.reload(), Reload::Changed(Vec::new()));
        assert_eq!(store.snapshot().error, None);
    }

    #[test]
    fn a_list_at_the_top_is_an_error() {
        let (_folder, store) = store_with("- a\n- b\n");
        assert!(store.snapshot().error.is_some());
    }

    #[test]
    fn a_write_keeps_comments_and_every_other_byte() {
        let (_folder, mut store) = store_with(COMMENTED);
        let changed = store
            .write(&change(&["appearance"], json!("dark"), json!("system")))
            .unwrap();
        assert_eq!(changed, vec![key(&["appearance"])]);
        let on_disk = fs::read_to_string(&store.path).unwrap();
        assert_eq!(on_disk, COMMENTED.replace("system", "dark"));
        assert_eq!(store.reload(), Reload::Unchanged);
    }

    #[test]
    fn a_write_of_a_key_changed_on_disk_is_a_conflict() {
        let (_folder, mut store) = store_with(COMMENTED);
        fs::write(&store.path, COMMENTED.replace("system", "light")).unwrap();
        store.reload();
        let error = store
            .write(&change(&["appearance"], json!("dark"), json!("system")))
            .unwrap_err();
        assert!(matches!(error, SetError::Conflict { file_value } if file_value == json!("light")));
        let on_disk = fs::read_to_string(&store.path).unwrap();
        assert!(on_disk.contains("appearance: light"));
    }

    #[test]
    fn a_key_not_in_the_file_was_shown_as_null() {
        let (_folder, mut store) = store_with(COMMENTED);
        let changed = store
            .write(&change(&["notify", "sound"], json!(false), Value::Null))
            .unwrap();
        assert_eq!(changed, vec![key(&["notify", "sound"])]);
    }

    #[test]
    fn a_broken_file_refuses_writes() {
        let (_folder, mut store) = store_with("appearance: [dark\n");
        let error = store
            .write(&change(&["appearance"], json!("dark"), Value::Null))
            .unwrap_err();
        assert!(matches!(error, SetError::Broken(_)));
        let on_disk = fs::read_to_string(&store.path).unwrap();
        assert_eq!(on_disk, "appearance: [dark\n");
    }
}
