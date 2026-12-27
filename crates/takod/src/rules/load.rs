use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
use tako_protocol::rule::{RuleList, RuleScope};

use super::paths::PathBases;
use super::repo::{self, RepoRules};
use super::scope::{self, Broken, Merged, Source};
use super::set::RuleSet;
use crate::arms::limits::Limits;
use crate::daemon::Daemon;
use crate::layout;

pub const PERMISSIONS_KEY: &str = "permissions";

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
        self.rules_for_arm(daemon, folders, bases, None)
    }

    pub fn rules_for_arm(
        &self,
        daemon: &Daemon,
        folders: &[PathBuf],
        bases: PathBases,
        limits: Option<&Limits>,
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
        let merged = merge(daemon, &inputs.global, &inputs.repos, limits);
        let denied = limits.map(Limits::denied).unwrap_or_default();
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
    merge(daemon, &global_lists(daemon), &repos, None)
}

fn merge(daemon: &Daemon, global: &Value, repos: &[RepoRules], limits: Option<&Limits>) -> Merged {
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
    sources.extend(limits.map(|limits| Source {
        scope: RuleScope::Repo,
        file: None,
        lists: limits.permissions.clone(),
    }));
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
