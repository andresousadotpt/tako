use std::collections::BTreeSet;

use serde_json::{Map, Value};
use tako_protocol::storage::KeyPath;

pub fn value_at<'a>(values: &'a Value, key: &[String]) -> Option<&'a Value> {
    key.iter().try_fold(values, |value, part| value.get(part))
}

pub fn file_value(values: &Value, key: &[String]) -> Value {
    value_at(values, key).cloned().unwrap_or(Value::Null)
}

pub fn changed_keys(old: &Value, new: &Value) -> Vec<KeyPath> {
    let mut changed = Vec::new();
    collect_changes(old, new, &mut Vec::new(), &mut changed);
    changed
}

fn collect_changes(old: &Value, new: &Value, key: &mut KeyPath, changed: &mut Vec<KeyPath>) {
    match (old, new) {
        (Value::Object(old_fields), Value::Object(new_fields)) => {
            for name in field_names(old_fields, new_fields) {
                key.push(name.clone());
                let old_field = old_fields.get(&name).unwrap_or(&Value::Null);
                let new_field = new_fields.get(&name).unwrap_or(&Value::Null);
                collect_changes(old_field, new_field, key, changed);
                key.pop();
            }
        }
        _ if old != new => changed.push(key.clone()),
        _ => {}
    }
}

fn field_names(old: &Map<String, Value>, new: &Map<String, Value>) -> BTreeSet<String> {
    old.keys().chain(new.keys()).cloned().collect()
}

pub fn merge_keys(first: Vec<KeyPath>, second: Vec<KeyPath>) -> Vec<KeyPath> {
    let all: BTreeSet<KeyPath> = first.into_iter().chain(second).collect();
    all.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn key(parts: &[&str]) -> KeyPath {
        parts.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn finds_a_nested_value() {
        let values = json!({"notify": {"sound": true}});
        assert_eq!(
            value_at(&values, &key(&["notify", "sound"])),
            Some(&json!(true))
        );
        assert_eq!(file_value(&values, &key(&["notify", "focus"])), Value::Null);
        assert_eq!(
            file_value(&values, &key(&["notify", "sound", "x"])),
            Value::Null
        );
    }

    #[test]
    fn lists_the_deepest_changed_keys() {
        let old = json!({"appearance": "dark", "notify": {"sound": true, "focus": true}});
        let new = json!({"appearance": "dark", "notify": {"sound": false, "focus": true}, "learning_dial": "deep"});
        assert_eq!(
            changed_keys(&old, &new),
            vec![key(&["learning_dial"]), key(&["notify", "sound"])]
        );
    }

    #[test]
    fn a_removed_key_is_a_change() {
        let old = json!({"appearance": "dark"});
        assert_eq!(changed_keys(&old, &json!({})), vec![key(&["appearance"])]);
    }

    #[test]
    fn a_list_changes_as_one_key() {
        let old = json!({"permissions": {"allow": ["run(npm test *)"]}});
        let new = json!({"permissions": {"allow": ["run(npm test *)", "read(.env)"]}});
        assert_eq!(
            changed_keys(&old, &new),
            vec![key(&["permissions", "allow"])]
        );
    }

    #[test]
    fn same_values_change_nothing() {
        let values = json!({"notify": {"sound": true}});
        assert!(changed_keys(&values, &values).is_empty());
    }

    #[test]
    fn merged_keys_are_sorted_with_no_repeats() {
        let merged = merge_keys(vec![key(&["b"]), key(&["a"])], vec![key(&["a"])]);
        assert_eq!(merged, vec![key(&["a"]), key(&["b"])]);
    }
}
