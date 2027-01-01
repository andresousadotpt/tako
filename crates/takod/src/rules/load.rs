use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;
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

#[derive(Debug, Clone, Copy)]
pub enum Own<'a> {
    Nothing,
    Arm(&'a Limits),
    Bot(&'a Setup),
}

impl<'a> Own<'a> {
    pub fn of(limits: Option<&'a Limits>, bot: Option<&'a Setup>) -> Own<'a> {
        match (bot, limits) {
            (Some(bot), _) => Own::Bot(bot),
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
            Own::Bot(bot) => vec![
                scope::shipped_for_bots(),
                source(RuleScope::Bot, &bot.permissions),
            ],
        }
    }

    fn denied(self) -> BTreeSet<RuleType> {
        match self {
            Own::Arm(limits) => limits.denied(),
            Own::Nothing | Own::Bot(_) => BTreeSet::new(),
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
