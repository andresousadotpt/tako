use std::path::PathBuf;

use serde_json::Value;
use tako_protocol::rule::{RuleList, RuleScope};

use super::rule::{self, Pattern, Rule};
use super::shipped::{SHIPPED_DENY, SHIPPED_DENY_FOR_BOTS};

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub scope: RuleScope,
    pub file: Option<PathBuf>,
    pub lists: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub scope: RuleScope,
    pub list: RuleList,
    pub rule: Rule,
    pub file: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    pub scope: RuleScope,
    pub list: Option<RuleList>,
    pub text: String,
    pub file: Option<PathBuf>,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Merged {
    pub rules: Vec<Listed>,
    pub broken: Vec<Broken>,
}

pub fn shipped() -> Source {
    Source {
        scope: RuleScope::Shipped,
        file: None,
        lists: serde_json::json!({ "deny": SHIPPED_DENY }),
    }
}

pub fn shipped_for_bots() -> Source {
    Source {
        lists: serde_json::json!({ "deny": SHIPPED_DENY_FOR_BOTS }),
        ..shipped()
    }
}

pub fn merge(sources: &[Source]) -> Merged {
    let mut merged = Merged::default();
    for source in sources {
        read_source(source, &mut merged);
    }
    let dropped = dropped_rules(&merged);
    merged.rules.retain(|listed| {
        let is_dropped =
            listed.scope == RuleScope::Shipped && dropped.contains(&listed.rule.pattern);
        !is_dropped
    });
    merged
}

fn dropped_rules(merged: &Merged) -> Vec<Pattern> {
    merged
        .rules
        .iter()
        .filter(|listed| listed.list == RuleList::Drop)
        .map(|listed| listed.rule.pattern.clone())
        .collect()
}

fn read_source(source: &Source, merged: &mut Merged) {
    let fields = match &source.lists {
        Value::Null => return,
        Value::Object(fields) => fields,
        _ => {
            merged.broken.push(broken(
                source,
                None,
                String::new(),
                "Permission rules must hold allow, ask, deny, or drop lists.",
            ));
            return;
        }
    };
    for (key, value) in fields {
        match RuleList::ALL.into_iter().find(|list| list.key() == key) {
            Some(list) => read_list(source, list, value, merged),
            None => merged.broken.push(broken(
                source,
                None,
                key.clone(),
                "Use allow, ask, deny, or drop here.",
            )),
        }
    }
}

fn read_list(source: &Source, list: RuleList, value: &Value, merged: &mut Merged) {
    let Some(items) = value.as_array() else {
        merged.broken.push(broken(
            source,
            Some(list),
            list.key().to_string(),
            "This must be a list of rules.",
        ));
        return;
    };
    for item in items {
        let text = item
            .as_str()
            .map_or_else(|| item.to_string(), str::to_string);
        match read_rule(source, list, &text) {
            Ok(rule) => merged.rules.push(Listed {
                scope: source.scope,
                list,
                rule,
                file: source.file.clone(),
            }),
            Err(message) => merged
                .broken
                .push(broken(source, Some(list), text, &message)),
        }
    }
}

fn read_rule(source: &Source, list: RuleList, text: &str) -> Result<Rule, String> {
    if list == RuleList::Drop && source.scope != RuleScope::Global {
        return Err("Only ~/.tako/settings.yaml can drop a shipped rule.".to_string());
    }
    rule::parse(text)
}

fn broken(source: &Source, list: Option<RuleList>, text: String, message: &str) -> Broken {
    Broken {
        scope: source.scope,
        list,
        text,
        file: source.file.clone(),
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn source(scope: RuleScope, lists: Value) -> Source {
        Source {
            scope,
            file: None,
            lists,
        }
    }

    fn texts(merged: &Merged, list: RuleList) -> Vec<String> {
        merged
            .rules
            .iter()
            .filter(|listed| listed.list == list)
            .map(|listed| listed.rule.to_string())
            .collect()
    }

    #[test]
    fn every_scope_adds_its_rules() {
        let merged = merge(&[
            shipped(),
            source(RuleScope::Global, json!({"allow": ["run(npm test *)"]})),
            source(
                RuleScope::Repo,
                json!({"allow": ["run(cargo fmt)"], "ask": ["fetch(example.com)"]}),
            ),
        ]);
        assert_eq!(
            texts(&merged, RuleList::Allow),
            ["run(npm test *)", "run(cargo fmt)"]
        );
        assert_eq!(texts(&merged, RuleList::Ask), ["fetch(example.com)"]);
        assert_eq!(texts(&merged, RuleList::Deny), SHIPPED_DENY);
    }

    #[test]
    fn drop_in_the_global_file_turns_a_shipped_rule_off() {
        let merged = merge(&[
            shipped(),
            source(RuleScope::Global, json!({"drop": ["run( gh  * )"]})),
        ]);
        assert!(!texts(&merged, RuleList::Deny).contains(&"run(gh *)".to_string()));
        assert!(texts(&merged, RuleList::Deny).contains(&"run(git push *)".to_string()));
    }

    #[test]
    fn drop_in_a_repo_file_is_ignored_and_reported() {
        let merged = merge(&[
            shipped(),
            source(RuleScope::Repo, json!({"drop": ["run(git push *)"]})),
        ]);
        assert!(texts(&merged, RuleList::Deny).contains(&"run(git push *)".to_string()));
        assert_eq!(
            merged.broken[0].message,
            "Only ~/.tako/settings.yaml can drop a shipped rule."
        );
    }

    #[test]
    fn drop_never_removes_your_own_deny_rule() {
        let merged = merge(&[source(
            RuleScope::Global,
            json!({"deny": ["run(gh *)"], "drop": ["run(gh *)"]}),
        )]);
        assert_eq!(texts(&merged, RuleList::Deny), ["run(gh *)"]);
    }

    #[test]
    fn a_broken_rule_is_reported_and_the_rest_still_load() {
        let merged = merge(&[source(
            RuleScope::Global,
            json!({"allow": ["run(npm test *)", "exec(ls)", 3], "extra": []}),
        )]);
        assert_eq!(texts(&merged, RuleList::Allow), ["run(npm test *)"]);
        let broken: Vec<&str> = merged
            .broken
            .iter()
            .map(|item| item.text.as_str())
            .collect();
        assert_eq!(broken, ["exec(ls)", "3", "extra"]);
    }
}
