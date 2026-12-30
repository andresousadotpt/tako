use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::profile::Delivery;
use super::start::StartPlan;

pub const META_PATH_SEPARATOR: char = '.';
pub const FOLDER: &str = "{folder}";

pub fn apply(plan: StartPlan, delivery: &Delivery) -> StartPlan {
    apply_for_folders(plan, delivery, &[])
}

pub fn apply_for_folders(
    mut plan: StartPlan,
    delivery: &Delivery,
    folders: &[PathBuf],
) -> StartPlan {
    let spellings = folder_spellings(folders);
    plan.args.extend(delivery.args.iter().cloned());
    for (name, value) in &delivery.env {
        let value = for_each_folder(value, &spellings);
        set_env(&mut plan.env, name, env_text(&value));
    }
    for (path, value) in &delivery.meta {
        put_at(&mut plan.meta, path, for_each_folder(value, &spellings));
    }
    plan
}

pub fn set_env(env: &mut Vec<(String, OsString)>, name: &str, value: OsString) {
    let existing = env.iter_mut().find(|(known, _)| known == name);
    match existing {
        Some((_, text)) => *text = joined_config(text, &value).unwrap_or(value),
        None => env.push((name.to_string(), value)),
    }
}

fn joined_config(first: &OsStr, second: &OsStr) -> Option<OsString> {
    let object = |text: &OsStr| serde_json::from_str::<Map<String, Value>>(text.to_str()?).ok();
    let mut joined = object(first)?;
    add_config(&mut joined, object(second)?);
    Some(Value::Object(joined).to_string().into())
}

fn add_config(into: &mut Map<String, Value>, from: Map<String, Value>) {
    for (key, value) in from {
        match (into.get_mut(&key), value) {
            (Some(Value::Object(known)), Value::Object(more)) => add_config(known, more),
            (Some(Value::Array(known)), Value::Array(more)) => known.extend(more),
            (_, value) => {
                into.insert(key, value);
            }
        }
    }
}

fn folder_spellings(folders: &[PathBuf]) -> Vec<String> {
    folders
        .iter()
        .flat_map(|folder| spellings_of(folder))
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect()
}

fn spellings_of(folder: &Path) -> Vec<String> {
    let given = folder.to_string_lossy().into_owned();
    match fs::canonicalize(folder) {
        Ok(real) if real != folder => vec![given, real.to_string_lossy().into_owned()],
        _ => vec![given],
    }
}

fn for_each_folder(value: &Value, folders: &[String]) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .flat_map(|(key, child)| {
                    let child = for_each_folder(child, folders);
                    keys_for(key, folders)
                        .into_iter()
                        .map(move |key| (key, child.clone()))
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| for_each_folder(item, folders))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn keys_for(key: &str, folders: &[String]) -> Vec<String> {
    if !key.contains(FOLDER) {
        return vec![key.to_string()];
    }
    folders
        .iter()
        .map(|folder| key.replace(FOLDER, folder))
        .collect()
}

fn env_text(value: &Value) -> OsString {
    match value {
        Value::String(text) => OsString::from(text),
        other => OsString::from(other.to_string()),
    }
}

fn put_at(meta: &mut Map<String, Value>, path: &str, value: Value) {
    let Some((first, rest)) = path.split_once(META_PATH_SEPARATOR) else {
        meta.insert(path.to_string(), value);
        return;
    };
    let child = meta
        .entry(first.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !child.is_object() {
        *child = Value::Object(Map::new());
    }
    if let Value::Object(child) = child {
        put_at(child, rest, value);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;

    fn plan() -> StartPlan {
        StartPlan {
            program: PathBuf::from("/usr/local/bin/kiro-cli"),
            args: vec!["acp".to_string()],
            env: vec![("PATH".to_string(), OsString::from("/usr/bin"))],
            meta: Map::new(),
        }
    }

    #[test]
    fn adds_the_args_after_the_start_args() {
        let delivery = Delivery {
            args: vec!["--workspace-trust=untrusted".to_string()],
            ..Delivery::default()
        };
        assert_eq!(
            apply(plan(), &delivery).args,
            ["acp", "--workspace-trust=untrusted"]
        );
    }

    #[test]
    fn adds_a_text_env_value_as_it_is() {
        let delivery = Delivery {
            env: BTreeMap::from([("GEMINI_CLI_TRUST_WORKSPACE".to_string(), json!("false"))]),
            ..Delivery::default()
        };
        let env = apply(plan(), &delivery).env;
        assert_eq!(
            env[1],
            (
                "GEMINI_CLI_TRUST_WORKSPACE".to_string(),
                OsString::from("false")
            )
        );
    }

    #[test]
    fn writes_a_map_env_value_as_json_with_one_key_per_folder() {
        let delivery = Delivery {
            env: BTreeMap::from([(
                "CODEX_CONFIG".to_string(),
                json!({ "projects": { "{folder}": { "trust_level": "untrusted" } } }),
            )]),
            ..Delivery::default()
        };
        let folders = [PathBuf::from("/repos/api"), PathBuf::from("/repos/web")];
        let env = apply_for_folders(plan(), &delivery, &folders).env;
        let written: Value = serde_json::from_str(env[1].1.to_str().unwrap()).unwrap();
        assert_eq!(
            written,
            json!({ "projects": {
                "/repos/api": { "trust_level": "untrusted" },
                "/repos/web": { "trust_level": "untrusted" },
            } })
        );
    }

    #[test]
    fn two_maps_for_one_variable_become_one() {
        let mut env = plan().env;
        set_env(
            &mut env,
            "CONFIG",
            r#"{"agents":{"a":1},"rules":[1]}"#.into(),
        );
        set_env(
            &mut env,
            "CONFIG",
            r#"{"agents":{"b":2},"rules":[2]}"#.into(),
        );
        let written: Value = serde_json::from_str(env[1].1.to_str().unwrap()).unwrap();
        assert_eq!(
            written,
            json!({ "agents": { "a": 1, "b": 2 }, "rules": [1, 2] })
        );
    }

    #[test]
    fn a_plain_value_replaces_the_one_before() {
        let mut env = plan().env;
        set_env(&mut env, "PATH", "/bin".into());
        assert_eq!(env, [("PATH".to_string(), OsString::from("/bin"))]);
    }

    #[test]
    fn a_folder_key_with_no_folders_is_left_out() {
        let delivery = Delivery {
            env: BTreeMap::from([(
                "CODEX_CONFIG".to_string(),
                json!({ "projects": { "{folder}": { "trust_level": "untrusted" } } }),
            )]),
            ..Delivery::default()
        };
        let env = apply(plan(), &delivery).env;
        assert_eq!(env[1].1, OsString::from(r#"{"projects":{}}"#));
    }

    #[test]
    fn names_a_folder_by_its_real_path_too() {
        let real = tempfile::tempdir().unwrap();
        let link_parent = tempfile::tempdir().unwrap();
        let link = link_parent.path().join("api");
        std::os::unix::fs::symlink(real.path(), &link).unwrap();
        let spellings = folder_spellings(std::slice::from_ref(&link));
        let canonical = fs::canonicalize(real.path()).unwrap();
        assert!(spellings.contains(&link.display().to_string()));
        assert!(spellings.contains(&canonical.display().to_string()));
    }

    #[test]
    fn puts_each_meta_value_at_its_dotted_path() {
        let mut meta = Map::new();
        meta.insert("agent.options.trust".to_string(), json!(false));
        meta.insert("agent.options.sources".to_string(), json!(["user"]));
        let delivery = Delivery {
            meta,
            ..Delivery::default()
        };
        assert_eq!(
            Value::Object(apply(plan(), &delivery).meta),
            json!({ "agent": { "options": { "trust": false, "sources": ["user"] } } })
        );
    }
}
