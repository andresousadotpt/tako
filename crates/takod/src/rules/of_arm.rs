use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::arm::ArmId;

use super::action::Action;
use super::load::{self, Own, RuleCache};
use super::set::{RuleSet, Verdict};
use crate::attach_methods::arm_record;
use crate::daemon::Daemon;

pub struct ReadRules(Arc<RuleSet>);

impl ReadRules {
    pub fn of(daemon: &Daemon, arm: &ArmId) -> ReadRules {
        let known = arm_record(daemon, arm).ok();
        let (folders, bot, record) = known
            .map(|(file, record)| (file.folders, file.bot, Some(record)))
            .unwrap_or_default();
        let worktree = record.as_ref().and_then(|record| record.worktree_folder());
        let roots: Vec<PathBuf> = worktree
            .map(Path::to_path_buf)
            .into_iter()
            .chain(folders.iter().cloned())
            .collect();
        let limits = record.as_ref().and_then(|record| record.limits.as_ref());
        let bases = load::bases(daemon, &roots);
        let own = Own::of(limits, bot.as_ref().map(|bot| &bot.setup));
        ReadRules(RuleCache::default().rules_for_arm(daemon, &folders, bases, own))
    }

    pub fn why_not(&self, path: &Path) -> Option<String> {
        let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let actions = [Action::Read(path.to_path_buf()), Action::Read(real)];
        match self.0.verdict_of_your_rules(&actions, false) {
            Verdict::Deny(rule) => Some(format!("The rule {rule} keeps you out of this file.")),
            Verdict::Ask(Some(rule)) => Some(format!(
                "The rule {rule} asks the user first. Read this file with your own tool."
            )),
            Verdict::Ask(None) => {
                Some("A read rule is broken, so tako keeps this file closed.".to_string())
            }
            Verdict::Allow | Verdict::NotCovered => None,
        }
    }
}
