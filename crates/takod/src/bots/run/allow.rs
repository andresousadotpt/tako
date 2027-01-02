use std::fs;
use std::sync::Arc;

use serde_json::{Value, json};
use tako_protocol::RpcError;
use tako_protocol::bot::Refusal;
use tako_protocol::types::SessionId;

use super::{ready_to_run, start};
use crate::bots::found::{self, Found};
use crate::daemon::Daemon;
use crate::definition_methods;
use crate::definitions::bot::BOTS;
use crate::definitions::frontmatter;
use crate::rules::rule::{self, Rule};
use crate::rules::write::{Change, changed_list};
use crate::session_methods::in_background;

const PERMISSIONS: &str = "permissions";
const ALLOW: &str = "allow";
const NOTHING_PICKED: &str = "Pick what to allow first.";

pub async fn allow_and_run(
    daemon: &Arc<Daemon>,
    run: &SessionId,
    picked: &[String],
) -> Result<SessionId, RpcError> {
    daemon.refuse_new_work()?;
    let record = daemon.session_file(run)?.bot;
    let record = record.ok_or_else(|| RpcError::not_found("run", &run.0))?;
    let rules = rules_that_allow(&record.refusals, picked).map_err(RpcError::invalid_request)?;
    let found = found::one(daemon, &record.bot).await?;
    ready_to_run(&found)?;
    daemon.room_for(&record.bot)?;
    let adding = Arc::clone(daemon);
    in_background(move || add_to_its_file(&adding, &found, &rules)).await??;
    start(daemon, &record.bot, record.started_by).await
}

fn rules_that_allow(refusals: &[Refusal], picked: &[String]) -> Result<Vec<Rule>, String> {
    if picked.is_empty() {
        return Err(NOTHING_PICKED.to_string());
    }
    let mut rules = Vec::new();
    for what in picked {
        let refusal = refusals.iter().find(|refusal| refusal.what == *what);
        let refusal = refusal.ok_or_else(|| format!("tako didn't refuse {what} in this run."))?;
        if refusal.allowed_by.is_empty() {
            return Err(format!("No rule can allow {what}."));
        }
        for text in &refusal.allowed_by {
            rules.push(rule::parse(text).map_err(|error| error.to_string())?);
        }
    }
    Ok(rules)
}

fn add_to_its_file(daemon: &Daemon, found: &Found, rules: &[Rule]) -> Result<(), RpcError> {
    let path = &found.path;
    let cant_change =
        |why: String| RpcError::internal(format!("tako can't change {}: {why}", path.display()));
    let before = fs::read_to_string(path).map_err(|error| cant_change(error.to_string()))?;
    let bot = (BOTS.parse)(path, &before).map_err(|error| cant_change(error.message))?;
    let after = with_rules(&before, &bot.permissions, rules).map_err(cant_change)?;
    definition_methods::save_change(
        daemon,
        &BOTS,
        found.folder.as_deref(),
        (path, &before),
        &after,
    )
}

fn with_rules(text: &str, permissions: &Value, rules: &[Rule]) -> Result<String, String> {
    let mut allow = permissions.get(ALLOW).cloned().unwrap_or_default();
    for rule in rules {
        allow = changed_list(&allow, rule, Change::Add).map_err(|error| format!("{error:?}"))?;
    }
    if permissions.is_null() {
        return frontmatter::set_field(text, &[PERMISSIONS], &json!({ ALLOW: allow }));
    }
    frontmatter::set_field(text, &[PERMISSIONS, ALLOW], &allow)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tako_protocol::bot::BotId;

    use super::*;
    use crate::config::Config;

    const FILE: &str = "---\nname: fix-ci\n# Runs at night\ntrigger:\n    cron: 0 3 * * *\n---\n\nFix the flaky test.\n";

    fn refusals() -> Vec<Refusal> {
        let refusal = |what: &str, allowed_by: &[&str]| Refusal {
            what: what.to_string(),
            allowed_by: allowed_by.iter().map(|rule| rule.to_string()).collect(),
        };
        vec![
            refusal("npm test", &["run(npm test)"]),
            refusal("npm run lint && ls", &["run(npm run lint)", "run(ls)"]),
            refusal("git push", &[]),
        ]
    }

    fn picked(what: &[&str]) -> Result<Vec<String>, String> {
        let what: Vec<String> = what.iter().map(|one| one.to_string()).collect();
        let rules = rules_that_allow(&refusals(), &what)?;
        Ok(rules.iter().map(Rule::to_string).collect())
    }

    fn allowed_in(text: &str) -> Value {
        let bot = (BOTS.parse)(Path::new("fix-ci.md"), text).unwrap();
        bot.permissions[ALLOW].clone()
    }

    #[test]
    fn only_what_tako_refused_in_the_run_can_be_allowed() {
        assert_eq!(
            picked(&["npm test", "npm run lint && ls"]).unwrap(),
            ["run(npm test)", "run(npm run lint)", "run(ls)"]
        );
        assert_eq!(picked(&[]).unwrap_err(), NOTHING_PICKED);
        assert_eq!(
            picked(&["npm test", "rm -rf /"]).unwrap_err(),
            "tako didn't refuse rm -rf / in this run."
        );
        assert_eq!(
            picked(&["git push"]).unwrap_err(),
            "No rule can allow git push."
        );
    }

    #[test]
    fn your_own_bots_file_gets_the_rule() {
        let home = tempfile::tempdir().unwrap();
        let daemon = Daemon::new(Config::new(home.path().to_path_buf()));
        let path = home.path().join("fix-ci.md");
        fs::write(&path, FILE).unwrap();
        let found = Found {
            id: BotId {
                repo: None,
                name: "fix-ci".to_string(),
            },
            read: (BOTS.parse)(&path, FILE),
            path: path.clone(),
            folder: None,
            on: true,
        };
        let rule = rule::parse("run(npm test)").unwrap();
        add_to_its_file(&daemon, &found, &[rule]).unwrap();
        let changed = fs::read_to_string(&path).unwrap();
        assert_eq!(allowed_in(&changed), json!(["run(npm test)"]));
    }

    #[test]
    fn the_rule_goes_in_the_bots_file_and_the_rest_stays() {
        let rules = [rule::parse("run(npm test)").unwrap()];
        let first = with_rules(FILE, &Value::Null, &rules).unwrap();
        assert!(first.contains("# Runs at night\n"), "{first}");
        assert!(first.ends_with("---\n\nFix the flaky test.\n"), "{first}");
        assert_eq!(allowed_in(&first), json!(["run(npm test)"]));
        let more = [
            rule::parse("run(npm test)").unwrap(),
            rule::parse("run(ls)").unwrap(),
        ];
        let permissions = json!({ "allow": ["run(npm test)"] });
        let second = with_rules(&first, &permissions, &more).unwrap();
        assert_eq!(allowed_in(&second), json!(["run(npm test)", "run(ls)"]));
    }
}
