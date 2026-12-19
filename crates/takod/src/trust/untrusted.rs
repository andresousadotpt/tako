use std::ffi::OsString;

use serde_json::{Map, Value};

use crate::agents::profile::Delivery;
use crate::agents::start::StartPlan;

pub const META_PATH_SEPARATOR: char = '.';

pub fn apply(mut plan: StartPlan, delivery: &Delivery) -> StartPlan {
    plan.args.extend(delivery.args.iter().cloned());
    plan.env.extend(
        delivery
            .env
            .iter()
            .map(|(name, value)| (name.clone(), OsString::from(value))),
    );
    for (path, value) in &delivery.meta {
        put_at(&mut plan.meta, path, value.clone());
    }
    plan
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
    use std::path::PathBuf;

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
    fn adds_the_env() {
        let delivery = Delivery {
            env: BTreeMap::from([(
                "GEMINI_CLI_TRUST_WORKSPACE".to_string(),
                "false".to_string(),
            )]),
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
