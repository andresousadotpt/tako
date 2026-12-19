use std::collections::BTreeMap;
use std::str::FromStr;

use serde_json::{Number, Value};
use yaml_edit::{Mapping, ScalarValue, YamlFile, YamlValue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    Unreadable(String),
    NotAMapping,
    EmptyKey,
}

pub fn set_value(text: &str, key: &[String], value: &Value) -> Result<String, EditError> {
    let (last, parents) = key.split_last().ok_or(EditError::EmptyKey)?;
    let file =
        YamlFile::from_str(text).map_err(|error| EditError::Unreadable(error.to_string()))?;
    let root = file
        .ensure_document()
        .as_mapping()
        .ok_or(EditError::NotAMapping)?;
    let (mapping, missing_parents) = deepest_mapping(root, parents)?;
    match missing_parents.split_first() {
        None if value.is_null() => {
            mapping.remove(last);
        }
        None => mapping.set(last, to_yaml(value)),
        Some(_) if value.is_null() => {}
        Some((first, rest)) => mapping.set(first, nested(rest, last, value)),
    }
    Ok(file.to_string())
}

fn deepest_mapping(root: Mapping, parents: &[String]) -> Result<(Mapping, &[String]), EditError> {
    let mut mapping = root;
    for (depth, part) in parents.iter().enumerate() {
        if let Some(child) = mapping.get_mapping(part) {
            mapping = child;
        } else if mapping.contains_key(part) {
            return Err(EditError::NotAMapping);
        } else {
            return Ok((mapping, &parents[depth..]));
        }
    }
    Ok((mapping, &[]))
}

fn nested(parents: &[String], last: &str, value: &Value) -> YamlValue {
    let leaf = single_field(last, to_yaml(value));
    parents
        .iter()
        .rev()
        .fold(leaf, |inner, part| single_field(part, inner))
}

fn single_field(name: &str, value: YamlValue) -> YamlValue {
    YamlValue::Mapping(BTreeMap::from([(name.to_string(), value)]))
}

fn to_yaml(value: &Value) -> YamlValue {
    match value {
        Value::Null => YamlValue::Scalar(ScalarValue::null()),
        Value::Bool(flag) => YamlValue::Scalar(ScalarValue::from(*flag)),
        Value::Number(number) => YamlValue::Scalar(number_scalar(number)),
        Value::String(text) => YamlValue::Scalar(ScalarValue::from(text.as_str())),
        Value::Array(items) => YamlValue::Sequence(items.iter().map(to_yaml).collect()),
        Value::Object(fields) => YamlValue::Mapping(
            fields
                .iter()
                .map(|(name, field)| (name.clone(), to_yaml(field)))
                .collect(),
        ),
    }
}

fn number_scalar(number: &Number) -> ScalarValue {
    match number.as_i64() {
        Some(whole) => ScalarValue::from(whole),
        None => ScalarValue::from(number.as_f64().unwrap_or_default()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::*;
    use crate::yaml;

    const COMMENTED: &str = "\
# My settings
appearance: system   # follows macOS
notify:
    # where each event goes
    bot_stuck: notification
    guess_waits: in-tako
permissions:
    allow:
        - run(npm test *)
last: 3
";

    fn key(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| part.to_string()).collect()
    }

    fn parsed(text: &str) -> Value {
        yaml::parse(Path::new("settings.yaml"), text).unwrap()
    }

    fn lines_that_differ(old: &str, new: &str) -> Vec<String> {
        new.lines()
            .filter(|line| !old.lines().any(|old_line| old_line == *line))
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn changes_only_the_line_of_a_nested_key() {
        let edited =
            set_value(COMMENTED, &key(&["notify", "bot_stuck"]), &json!("in-tako")).unwrap();
        assert_eq!(
            edited,
            COMMENTED.replace("bot_stuck: notification", "bot_stuck: in-tako")
        );
    }

    #[test]
    fn keeps_a_trailing_comment() {
        let edited = set_value(COMMENTED, &key(&["appearance"]), &json!("dark")).unwrap();
        assert!(edited.contains("appearance: dark   # follows macOS\n"));
    }

    #[test]
    fn adds_a_missing_key_to_its_parent_block() {
        let edited = set_value(COMMENTED, &key(&["notify", "sound"]), &json!(true)).unwrap();
        assert_eq!(parsed(&edited)["notify"]["sound"], json!(true));
        assert_eq!(
            lines_that_differ(COMMENTED, &edited),
            vec!["    sound: true"]
        );
    }

    #[test]
    fn adds_a_missing_parent_block_at_the_end() {
        let edited = set_value(COMMENTED, &key(&["dictation", "language"]), &json!("pt")).unwrap();
        assert!(edited.starts_with(COMMENTED));
        assert_eq!(parsed(&edited)["dictation"]["language"], json!("pt"));
    }

    #[test]
    fn replaces_a_list() {
        let rules = json!(["run(npm test *)", "read(.env)"]);
        let edited = set_value(COMMENTED, &key(&["permissions", "allow"]), &rules).unwrap();
        assert_eq!(parsed(&edited)["permissions"]["allow"], rules);
        assert!(edited.contains("# where each event goes"));
    }

    #[test]
    fn null_removes_the_key() {
        let edited = set_value(COMMENTED, &key(&["last"]), &Value::Null).unwrap();
        assert_eq!(parsed(&edited).get("last"), None);
        assert!(edited.contains("# My settings"));
    }

    #[test]
    fn writes_into_a_file_with_only_a_comment() {
        let text = "# tako settings: https://example.com/settings\n";
        let edited = set_value(text, &key(&["appearance"]), &json!("dark")).unwrap();
        assert!(edited.starts_with(text));
        assert_eq!(parsed(&edited), json!({"appearance": "dark"}));
    }

    #[test]
    fn quotes_a_string_that_looks_like_another_type() {
        for text in ["true", "3", "a: b # c", "", "it's"] {
            let edited = set_value("x: 1\n", &key(&["x"]), &json!(text)).unwrap();
            assert_eq!(parsed(&edited)["x"], json!(text), "{edited}");
        }
    }

    #[test]
    fn writes_numbers() {
        for number in [json!(3), json!(-2), json!(1.5)] {
            let edited = set_value("x: 1\n", &key(&["x"]), &number).unwrap();
            assert_eq!(parsed(&edited)["x"], number);
        }
    }

    #[test]
    fn refuses_a_key_under_a_scalar() {
        let error = set_value(COMMENTED, &key(&["appearance", "dark"]), &json!(1)).unwrap_err();
        assert_eq!(error, EditError::NotAMapping);
    }

    #[test]
    fn refuses_an_empty_key() {
        assert_eq!(
            set_value(COMMENTED, &[], &json!(1)),
            Err(EditError::EmptyKey)
        );
    }
}
