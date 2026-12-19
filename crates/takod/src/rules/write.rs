use std::fs;
use std::io;
use std::path::Path;

use serde_json::Value;
use tako_protocol::rule::RuleList;

use super::rule::Rule;
use crate::{atomic, settings, yaml};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Add,
    Remove,
}

#[derive(Debug)]
pub enum WriteError {
    NotFound,
    Broken(String),
    Disk(io::Error),
}

pub fn changed_list(current: &Value, rule: &Rule, change: Change) -> Result<Value, WriteError> {
    let items = match current {
        Value::Null => Vec::new(),
        Value::Array(items) => items.clone(),
        _ => {
            return Err(WriteError::Broken(
                "The rule list isn't a list.".to_string(),
            ));
        }
    };
    let same = |item: &Value| {
        item.as_str()
            .and_then(|text| super::rule::parse(text).ok())
            .is_some_and(|parsed| parsed.pattern == rule.pattern)
    };
    let has_it = items.iter().any(same);
    match change {
        Change::Add if has_it => Ok(Value::Array(items)),
        Change::Add => {
            let mut added = items;
            added.push(Value::String(rule.to_string()));
            Ok(Value::Array(added))
        }
        Change::Remove if has_it => Ok(Value::Array(
            items.into_iter().filter(|item| !same(item)).collect(),
        )),
        Change::Remove => Err(WriteError::NotFound),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoEdit {
    pub before: Option<Vec<u8>>,
    pub after: Vec<u8>,
}

pub fn edit_repo_file(
    file: &Path,
    list: RuleList,
    rule: &Rule,
    change: Change,
) -> Result<RepoEdit, WriteError> {
    let before = read_text(file)?;
    let text = before.clone().unwrap_or_default();
    let values: Value = if text.trim().is_empty() {
        Value::Null
    } else {
        yaml::parse(file, &text).map_err(|error| WriteError::Broken(error.message))?
    };
    let current = values.get(list.key()).cloned().unwrap_or(Value::Null);
    let changed = changed_list(&current, rule, change)?;
    let key = [list.key().to_string()];
    let edited = settings::set_value(&text, &key, &changed)
        .map_err(|error| WriteError::Broken(format!("{error:?}")))?;
    Ok(RepoEdit {
        before: before.map(String::into_bytes),
        after: edited.into_bytes(),
    })
}

pub fn save_repo_file(file: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).map_err(WriteError::Disk)?;
    }
    atomic::replace_file(file, bytes).map_err(WriteError::Disk)
}

fn read_text(file: &Path) -> Result<Option<String>, WriteError> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(WriteError::Disk(error)),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::rules::rule::parse;

    #[test]
    fn adds_a_rule_once() {
        let rule = parse("run(cargo fmt *)").unwrap();
        let once = changed_list(&Value::Null, &rule, Change::Add).unwrap();
        let twice = changed_list(&once, &rule, Change::Add).unwrap();
        assert_eq!(twice, json!(["run(cargo fmt *)"]));
    }

    #[test]
    fn removes_a_rule_written_another_way() {
        let rule = parse("run(cargo fmt *)").unwrap();
        let removed = changed_list(
            &json!(["run( cargo  fmt * )", "read(.env)"]),
            &rule,
            Change::Remove,
        )
        .unwrap();
        assert_eq!(removed, json!(["read(.env)"]));
    }

    #[test]
    fn removing_a_missing_rule_is_not_found() {
        let rule = parse("read(.env)").unwrap();
        assert!(matches!(
            changed_list(&json!([]), &rule, Change::Remove),
            Err(WriteError::NotFound)
        ));
    }

    fn change_repo_file(file: &Path, list: RuleList, rule: &Rule, change: Change) -> RepoEdit {
        let edit = edit_repo_file(file, list, rule, change).unwrap();
        save_repo_file(file, &edit.after).unwrap();
        edit
    }

    #[test]
    fn an_edit_keeps_the_bytes_before_and_after() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(".tako/permissions.yaml");
        let rule = parse("run(cargo fmt *)").unwrap();
        let first = change_repo_file(&file, RuleList::Allow, &rule, Change::Add);
        assert_eq!(first.before, None);
        let second = change_repo_file(&file, RuleList::Allow, &rule, Change::Remove);
        assert_eq!(second.before, Some(first.after));
    }

    #[test]
    fn writes_the_repo_file_and_keeps_comments() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(".tako/permissions.yaml");
        let rule = parse("run(cargo fmt *)").unwrap();
        change_repo_file(&file, RuleList::Allow, &rule, Change::Add);
        let text = fs::read_to_string(&file).unwrap();
        let values: Value = yaml::parse(&file, &text).unwrap();
        assert_eq!(values["allow"], json!(["run(cargo fmt *)"]));
        fs::write(&file, format!("# team rules\n{text}")).unwrap();
        let other = parse("read(.env)").unwrap();
        change_repo_file(&file, RuleList::Deny, &other, Change::Add);
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("# team rules\n"), "{text}");
        let values: Value = yaml::parse(&file, &text).unwrap();
        assert_eq!(values["deny"], json!(["read(.env)"]));
        assert_eq!(values["allow"], json!(["run(cargo fmt *)"]));
    }
}
