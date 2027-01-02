use serde_json::{Map, Value, json};
use tako_protocol::agent::PermissionMode;
use tako_protocol::bot::Face;
use tako_protocol::bot::setup::{BotChange, BotKnowledge, BotRules, NewTrigger};

use super::{LIBRARY, MODES, NOTES};
use crate::definitions::frontmatter::{fields_of, set_body, set_field};

const PERMISSIONS: &str = "permissions";

pub fn apply(text: &str, change: &BotChange) -> Result<String, String> {
    let (field, value) = match change {
        BotChange::Goal(goal) => return set_body(text, goal.trim()),
        BotChange::Permissions(rules) => return with_rules(text, rules),
        BotChange::Face(face) => ("face", name_of(face)),
        BotChange::Trigger(trigger) => ("trigger", block_of(trigger)),
        BotChange::Repos(repos) => ("repos", list(repos)),
        BotChange::Loop(name) => ("loop", json!(name)),
        BotChange::Knowledge(knowledge) => ("knowledge", names_of(knowledge)),
        BotChange::Mcp(servers) => ("mcp", list(servers)),
        BotChange::Mode(mode) => ("mode", word_of(*mode)),
        BotChange::Reports(reports) => ("reports", json!(reports)),
    };
    set_field(text, &[field], &value)
}

fn word_of(mode: PermissionMode) -> Value {
    let mut modes = PermissionMode::ALL.iter().zip(MODES);
    let word = modes.find(|(one, _)| **one == mode).map(|(_, word)| word);
    json!(word)
}

fn list(items: &[String]) -> Value {
    if items.is_empty() {
        Value::Null
    } else {
        json!(items)
    }
}

fn name_of(face: &Face) -> Value {
    match face {
        Face::Image(path) => json!(path),
        drawn => json!(drawn),
    }
}

fn block_of(trigger: &NewTrigger) -> Value {
    match trigger {
        NewTrigger::You => Value::Null,
        NewTrigger::Cron { cron } => json!({ "cron": cron }),
        NewTrigger::YourPullRequests { every } => {
            json!({ "heartbeat": { "prs": "mine", "every": every } })
        }
        NewTrigger::Command { run, every } => {
            json!({ "heartbeat": { "run": run, "every": every } })
        }
        NewTrigger::Webhook { events } => {
            json!({ "webhook": { "from": "github", "events": events } })
        }
    }
}

fn names_of(knowledge: &BotKnowledge) -> Value {
    let words = [(LIBRARY, knowledge.library), (NOTES, knowledge.notes)];
    let words = words.into_iter().filter(|(_, has)| *has);
    let words = words.map(|(word, _)| word.to_string());
    json!(
        words
            .chain(knowledge.paths.iter().cloned())
            .collect::<Vec<_>>()
    )
}

fn with_rules(text: &str, rules: &BotRules) -> Result<String, String> {
    let lists = [
        ("allow", &rules.allow),
        ("ask", &rules.ask),
        ("deny", &rules.deny),
    ];
    let given: Map<String, Value> = lists
        .iter()
        .filter(|(_, rules)| !rules.is_empty())
        .map(|(name, rules)| (name.to_string(), json!(rules)))
        .collect();
    if given.is_empty() {
        return set_field(text, &[PERMISSIONS], &Value::Null);
    }
    let fields = fields_of(text)?;
    let Some(now) = fields.get(PERMISSIONS).filter(|now| now.is_object()) else {
        return set_field(text, &[PERMISSIONS], &Value::Object(given));
    };
    let mut text = text.to_string();
    for (name, rules) in lists {
        let rules = list(rules);
        if now.get(name).unwrap_or(&Value::Null) != &rules {
            text = set_field(&text, &[PERMISSIONS, name], &rules)?;
        }
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tako_protocol::bot::Reports;

    use super::super::{BOTS, Bot, Trigger};
    use super::*;

    const FILE: &str = "---\nname: fix-ci # its name\n# only these\nmcp: [sentry]\npermissions:\n    # tests\n    allow:\n        - run(npm test)\n    ask: [\"run(git push)\"]\n---\n\nFix the flaky test.\n";

    fn read(text: &str) -> Bot {
        (BOTS.parse)(Path::new("fix-ci.md"), text).unwrap_or_else(|error| {
            panic!("{}\n{text}", error.message);
        })
    }

    fn changed(change: BotChange) -> Bot {
        let text = apply(FILE, &change).unwrap();
        assert!(
            text.contains("name: fix-ci # its name\n# only these\n"),
            "{text}"
        );
        read(&text)
    }

    #[test]
    fn each_field_changes_alone() {
        let before = read(FILE);
        let expected = |change: fn(&mut Bot)| {
            let mut after = before.clone();
            change(&mut after);
            after
        };
        assert_eq!(
            changed(BotChange::Mode(PermissionMode::ReadOnly)),
            expected(|bot| bot.mode = PermissionMode::ReadOnly)
        );
        assert_eq!(
            changed(BotChange::Face(Face::Frog)),
            expected(|bot| bot.face = Face::Frog)
        );
        assert_eq!(
            changed(BotChange::Reports(Some(Reports::Tako))),
            expected(|bot| bot.reports = Some(Reports::Tako))
        );
        assert_eq!(
            changed(BotChange::Repos(vec!["~/repos/api".to_string()])),
            expected(|bot| bot.repos = vec!["~/repos/api".to_string()])
        );
        assert_eq!(
            changed(BotChange::Loop(Some("ship".to_string()))),
            expected(|bot| bot.loop_name = Some("ship".to_string()))
        );
        assert_eq!(
            changed(BotChange::Goal("Fix it.\n\n- all of it".to_string())),
            expected(|bot| bot.goal = "Fix it.\n\n- all of it".to_string())
        );
        let knowledge = BotKnowledge {
            library: false,
            notes: true,
            paths: vec!["~/docs".to_string()],
        };
        assert_eq!(
            changed(BotChange::Knowledge(knowledge)),
            expected(|bot| {
                bot.knowledge.library = false;
                bot.knowledge.notes = true;
                bot.knowledge.paths = vec!["~/docs".to_string()];
            })
        );
    }

    #[test]
    fn a_bot_gets_every_trigger_and_loses_it_again() {
        let every = || "5m".to_string();
        let triggers = [
            NewTrigger::Cron {
                cron: "0 9 * * 1".to_string(),
            },
            NewTrigger::YourPullRequests { every: every() },
            NewTrigger::Command {
                run: "./status.sh: \"all\"".to_string(),
                every: every(),
            },
            NewTrigger::Webhook {
                events: vec!["issues".to_string(), "check_run".to_string()],
            },
        ];
        let mut text = FILE.to_string();
        for trigger in triggers {
            text = apply(&text, &BotChange::Trigger(trigger.clone())).unwrap();
            let read = read(&text).trigger;
            let is_the_same = match (&trigger, &read) {
                (NewTrigger::Cron { cron }, Trigger::Cron(read)) => read.line() == cron,
                (NewTrigger::Webhook { events }, Trigger::Webhook { events: read }) => {
                    read == events
                }
                (_, Trigger::Heartbeat(read)) => read.every.as_secs() == 300,
                _ => false,
            };
            assert!(is_the_same, "{trigger:?} {read:?}");
        }
        text = apply(&text, &BotChange::Trigger(NewTrigger::You)).unwrap();
        assert_eq!(text, FILE);
    }

    #[test]
    fn only_the_list_that_changed_is_written_again() {
        let list = |rules: &[&str]| rules.iter().map(|rule| rule.to_string()).collect();
        let rules = |allow: &[&str], deny: &[&str]| BotRules {
            allow: list(allow),
            ask: Vec::new(),
            deny: list(deny),
        };
        let more = rules(&["run(npm test)"], &["read(.env)"]);
        let text = apply(FILE, &BotChange::Permissions(more)).unwrap();
        assert!(text.contains("    # tests\n"), "{text}");
        assert_eq!(
            read(&text).permissions,
            json!({ "allow": ["run(npm test)"], "deny": ["read(.env)"] })
        );
        let none = BotChange::Permissions(rules(&[], &[]));
        let text = apply(FILE, &none).unwrap();
        assert!(!text.contains("permissions"), "{text}");
        let new = "---\nname: fix-ci\n---\n\nFix it.\n";
        let text = apply(new, &BotChange::Permissions(rules(&[], &["read(.env)"]))).unwrap();
        assert_eq!(read(&text).permissions, json!({ "deny": ["read(.env)"] }));
        assert_eq!(apply(&text, &none).unwrap(), new);
    }
}
