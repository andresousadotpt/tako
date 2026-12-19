use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Map, Value};
use tako_protocol::storage::FileError;

use super::list::{SERVERS_KEY, json_error};
use crate::atomic;
use crate::rules::write::RepoEdit;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    Broken(FileError),
    Taken,
    Missing,
    Write(String),
}

struct Opened {
    before: Option<Vec<u8>>,
    file: Map<String, Value>,
}

pub fn add(path: &Path, name: &str, entry: Value) -> Result<RepoEdit, EditError> {
    let mut opened = open(path)?;
    let added = change_servers(&mut opened.file, |servers| {
        if servers.contains_key(name) {
            return Err(EditError::Taken);
        }
        servers.insert(name.to_string(), entry);
        Ok(())
    });
    added.and_then(|()| render(opened))
}

pub fn remove(path: &Path, name: &str) -> Result<RepoEdit, EditError> {
    let mut opened = open(path)?;
    let removed = change_servers(&mut opened.file, |servers| servers.shift_remove(name));
    if removed.is_none() {
        return Err(EditError::Missing);
    }
    render(opened)
}

fn open(path: &Path) -> Result<Opened, EditError> {
    let before = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(EditError::Write(error.to_string())),
    };
    let file = match &before {
        Some(bytes) => parse(path, bytes)?,
        None => Map::new(),
    };
    Ok(Opened { before, file })
}

fn parse(path: &Path, bytes: &[u8]) -> Result<Map<String, Value>, EditError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|error| EditError::Broken(json_error(path, &error)))?;
    let Value::Object(file) = value else {
        return Err(EditError::Broken(shape_error(path)));
    };
    if file
        .get(SERVERS_KEY)
        .is_some_and(|servers| !servers.is_object())
    {
        return Err(EditError::Broken(shape_error(path)));
    }
    Ok(file)
}

fn shape_error(path: &Path) -> FileError {
    FileError {
        path: path.to_path_buf(),
        line: None,
        column: None,
        message: "The file must be an object with an mcpServers object.".to_string(),
    }
}

fn change_servers<T>(
    file: &mut Map<String, Value>,
    change: impl FnOnce(&mut Map<String, Value>) -> T,
) -> T {
    let servers = file
        .entry(SERVERS_KEY.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(servers) = servers {
        return change(servers);
    }
    let mut fresh = Map::new();
    let result = change(&mut fresh);
    *servers = Value::Object(fresh);
    result
}

fn render(opened: Opened) -> Result<RepoEdit, EditError> {
    let mut after = serde_json::to_vec_pretty(&Value::Object(opened.file))
        .map_err(|error| EditError::Write(error.to_string()))?;
    after.push(b'\n');
    Ok(RepoEdit {
        before: opened.before,
        after,
    })
}

pub fn save(path: &Path, after: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    atomic::replace_file(path, after)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn saved(path: &Path, edit: Result<RepoEdit, EditError>) -> Result<RepoEdit, EditError> {
        let edit = edit?;
        save(path, &edit.after).unwrap();
        Ok(edit)
    }

    fn read(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn adds_a_server_and_keeps_the_order_of_the_others() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("mcp.json");
        fs::write(
            &path,
            r#"{"mcpServers": {"zed": {"command": "z"}, "alpha": {"command": "a"}}, "other": 1}"#,
        )
        .unwrap();
        let linear = json!({"url": "https://mcp.linear.app/mcp"});
        saved(&path, add(&path, "linear", linear)).unwrap();
        let file = read(&path);
        let names: Vec<&String> = file["mcpServers"].as_object().unwrap().keys().collect();
        assert_eq!(names, ["zed", "alpha", "linear"]);
        assert_eq!(file["other"], 1);
    }

    #[test]
    fn creates_a_missing_file_and_its_folder() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(".agents/mcp.json");
        let change = saved(&path, add(&path, "docs", json!({"command": "docs-mcp"}))).unwrap();
        assert!(change.before.is_none());
        assert_eq!(
            read(&path),
            json!({"mcpServers": {"docs": {"command": "docs-mcp"}}})
        );
    }

    #[test]
    fn refuses_a_name_the_file_already_has() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("mcp.json");
        saved(&path, add(&path, "docs", json!({"command": "a"}))).unwrap();
        assert_eq!(
            saved(&path, add(&path, "docs", json!({"command": "b"}))),
            Err(EditError::Taken)
        );
    }

    #[test]
    fn removes_a_server_or_says_its_missing() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("mcp.json");
        saved(&path, add(&path, "docs", json!({"command": "a"}))).unwrap();
        saved(&path, remove(&path, "docs")).unwrap();
        assert_eq!(read(&path), json!({"mcpServers": {}}));
        assert_eq!(saved(&path, remove(&path, "docs")), Err(EditError::Missing));
    }

    #[test]
    fn a_file_that_doesnt_parse_isnt_touched() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("mcp.json");
        fs::write(&path, "{\n  \"mcpServers\": {,\n").unwrap();
        let Err(EditError::Broken(error)) =
            saved(&path, add(&path, "docs", json!({"command": "a"})))
        else {
            panic!("a broken file was edited");
        };
        assert_eq!(error.line, Some(2));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"mcpServers\": {,\n"
        );
    }
}
