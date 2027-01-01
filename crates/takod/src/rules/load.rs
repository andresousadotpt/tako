use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};
use tako_protocol::rule::{RuleList, RuleScope};

use super::paths::PathBases;
use super::repo::{self, RepoRules};
use super::rule::RuleType;
use super::scope::{self, Broken, Merged, Source};
use super::set::RuleSet;
use crate::arms::limits::Limits;
use crate::bots::record::Setup;
use crate::daemon::Daemon;
use crate::layout;

pub const PERMISSIONS_KEY: &str = "permissions";
const DENY: &str = "deny";

#[derive(Debug, Clone, Copy)]
pub enum Own<'a> {
    Nothing,
    Arm(&'a Limits),
    Bot(&'a Setup, Option<&'a Limits>),
}

impl<'a> Own<'a> {
    pub fn of(limits: Option<&'a Limits>, bot: Option<&'a Setup>) -> Own<'a> {
        match (bot, limits) {
            (Some(bot), limits) => Own::Bot(bot, limits),
            (None, Some(limits)) => Own::Arm(limits),
            (None, None) => Own::Nothing,
        }
    }

    fn sources(self) -> Vec<Source> {
        let source = |scope, lists: &Value| Source {
            scope,
            file: None,
            lists: lists.clone(),
        };
        match self {
            Own::Nothing => Vec::new(),
            Own::Arm(limits) => vec![source(RuleScope::Repo, &limits.permissions)],
            Own::Bot(bot, limits) => {
                let denied = limits.map(|limits| json!({ DENY: limits.permissions[DENY] }));
                let denied = denied.filter(|lists| !lists[DENY].is_null());
                let of_the_arm = denied.map(|lists| source(RuleScope::Repo, &lists));
                let of_the_bot = [
                    scope::shipped_for_bots(),
                    source(RuleScope::Bot, &bot.permissions),
                ];
                of_the_bot.into_iter().chain(of_the_arm).collect()
            }
        }
    }

    fn denied(self) -> BTreeSet<RuleType> {
        match self {
            Own::Arm(limits) | Own::Bot(_, Some(limits)) => limits.denied(),
            Own::Nothing | Own::Bot(_, None) => BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Inputs {
    global: Value,
    repos: Vec<RepoRules>,
    bases: PathBases,
}

#[derive(Default)]
pub struct RuleCache {
    last: Mutex<Option<(Inputs, Arc<RuleSet>)>>,
}

impl RuleCache {
    pub fn rules(&self, daemon: &Daemon, folders: &[PathBuf], bases: PathBases) -> Arc<RuleSet> {
        self.rules_for_arm(daemon, folders, bases, Own::Nothing)
    }

    pub fn rules_for_arm(
        &self,
        daemon: &Daemon,
        folders: &[PathBuf],
        bases: PathBases,
        own: Own<'_>,
    ) -> Arc<RuleSet> {
        let inputs = Inputs {
            global: global_lists(daemon),
            repos: repo::read(daemon, folders),
            bases,
        };
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((last_inputs, rules)) = last.as_ref()
            && *last_inputs == inputs
        {
            return Arc::clone(rules);
        }
        let merged = merge(daemon, &inputs.global, &inputs.repos, own);
        let denied = own.denied();
        let rules = Arc::new(RuleSet::compile(&merged, &inputs.bases).without(denied));
        *last = Some((inputs, Arc::clone(&rules)));
        rules
    }
}

pub fn bases(daemon: &Daemon, roots: &[PathBuf]) -> PathBases {
    PathBases::new(daemon.config().agent_env.user_home.as_deref(), roots)
}

pub fn merged(daemon: &Daemon, folders: &[PathBuf]) -> Merged {
    let repos = repo::read(daemon, folders);
    merge(daemon, &global_lists(daemon), &repos, Own::Nothing)
}

fn merge(daemon: &Daemon, global: &Value, repos: &[RepoRules], own: Own<'_>) -> Merged {
    let mut sources = vec![
        scope::shipped(),
        Source {
            scope: RuleScope::Global,
            file: Some(layout::settings_path(&daemon.config().home)),
            lists: global.clone(),
        },
    ];
    let mut unreadable = Vec::new();
    for rules in repos {
        if let Some(why) = &rules.ignored {
            unreadable.push(Broken {
                scope: RuleScope::Repo,
                list: None,
                text: String::new(),
                file: Some(rules.file.clone()),
                message: why.to_string(),
            });
            continue;
        }
        match repo::lists(rules) {
            Ok(lists) => sources.push(Source {
                scope: RuleScope::Repo,
                file: Some(rules.file.clone()),
                lists,
            }),
            Err(message) => unreadable.push(Broken {
                scope: RuleScope::Repo,
                list: Some(RuleList::Deny),
                text: String::new(),
                file: Some(rules.file.clone()),
                message,
            }),
        }
    }
    sources.extend(own.sources());
    let mut merged = scope::merge(&sources);
    merged.broken.extend(unreadable);
    merged
}

fn global_lists(daemon: &Daemon) -> Value {
    daemon
        .settings()
        .values
        .get(PERMISSIONS_KEY)
        .cloned()
        .unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use tako_protocol::arm_file::ArmTool;

    use super::*;

    fn setup() -> Setup {
        Setup {
            permissions: json!({ "allow": ["run(npm test)"] }),
            mcp: Vec::new(),
            library: true,
            notes: false,
            loop_name: Some("ship".to_string()),
        }
    }

    fn limits(permissions: Value) -> Limits {
        Limits {
            arm_file: "reader".to_string(),
            tools: BTreeSet::from([ArmTool::Read]),
            permissions,
        }
    }

    #[test]
    fn an_arm_of_a_bot_takes_away_and_allows_nothing_more() {
        let setup = setup();
        let limits = limits(json!({ "allow": ["run(curl *)"], "deny": ["read(docs/**)"] }));
        let own = Own::of(Some(&limits), Some(&setup));

        let sources = own.sources();

        assert_eq!(
            sources.last().unwrap().lists,
            json!({ "deny": ["read(docs/**)"] })
        );
        assert_eq!(sources.len(), 3);
        assert!(own.denied().contains(&RuleType::Edit));
    }

    #[test]
    fn a_bot_and_an_arm_with_no_deny_rules_add_none() {
        let setup = setup();
        let limits = limits(Value::Null);
        assert_eq!(Own::of(Some(&limits), Some(&setup)).sources().len(), 2);
        let alone = Own::of(None, Some(&setup));
        assert_eq!(alone.sources().len(), 2);
        assert!(alone.denied().is_empty());
    }
}
