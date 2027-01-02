use serde::{Deserialize, Serialize};
use serde_json::Value;
use tako_protocol::arm::ArmId;
use tako_protocol::bot::{
    BotChanges, BotId, BotQuestion, BotRun, BotRunState, BotWork, ConfigChange, PullRequestHead,
    Refusal, StartedBy,
};

use crate::definitions::bot::Bot;
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::worktrees::BRANCH_PREFIX;

const MOST_REFUSALS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotRecord {
    pub bot: BotId,
    pub run: String,
    pub setup: Setup,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<PullRequestHead>,
    pub started_by: StartedBy,
    pub started: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    pub state: BotRunState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<BotQuestion>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refusals: Vec<Refusal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_the_agents_sandbox: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub config_changes: Vec<ConfigChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<BotChanges>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked_for: Option<PullRequestText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<String>,
    #[serde(default)]
    pub turns: u32,
    #[serde(default)]
    pub turns_with_no_tool: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PullRequestText {
    pub title: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub permissions: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mcp: Vec<String>,
    pub library: bool,
    pub notes: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    TheBot,
    InItsLoop,
}

impl Setup {
    pub fn of(bot: &Bot) -> Setup {
        Setup {
            permissions: bot.permissions.clone(),
            mcp: bot.mcp.clone(),
            library: bot.knowledge.library,
            notes: bot.knowledge.notes,
            loop_name: bot.loop_name.clone(),
        }
    }
}

impl BotRecord {
    pub fn branch(&self) -> String {
        format!("{BRANCH_PREFIX}/{}/{}", self.bot.name, self.run)
    }

    pub fn count_a_turn(&mut self, used_a_tool: bool) {
        self.turns += 1;
        self.turns_with_no_tool = if used_a_tool {
            0
        } else {
            self.turns_with_no_tool + 1
        };
    }

    pub fn goes_on(&mut self) {
        self.state = BotRunState::Working;
        self.ended = None;
        self.why = None;
        self.hears_you();
    }

    pub fn hears_you(&mut self) {
        self.report = None;
        self.asked_for = None;
        self.question = None;
        self.turns = 0;
        self.turns_with_no_tool = 0;
    }

    pub fn used_from_outside(&mut self, what: String) {
        self.outside.get_or_insert(what);
    }

    pub fn add_problem(&mut self, problem: String) {
        if !self.problems.contains(&problem) {
            self.problems.push(problem);
        }
    }

    pub fn add_refusal(&mut self, refusal: Refusal) {
        let is_listed = self.refusals.iter().any(|known| known.what == refusal.what);
        if !is_listed && self.refusals.len() < MOST_REFUSALS {
            self.refusals.push(refusal);
        }
    }
}

pub fn own_arm(file: &SessionFile) -> Option<&ArmRecord> {
    file.arms.first()
}

pub fn part_of(file: &SessionFile, arm: &ArmId) -> Part {
    match own_arm(file) {
        Some(own) if own.arm != *arm => Part::InItsLoop,
        _ => Part::TheBot,
    }
}

pub fn shown(file: &SessionFile) -> Option<BotRun> {
    let record = file.bot.clone()?;
    let work = own_arm(file).and_then(|arm| {
        Some(BotWork {
            folder: arm.place.as_ref()?.folder().to_path_buf(),
            branch: arm.branch().map(str::to_string),
            commit: record.commit,
            changes: record.changes,
            pull_request: record.pull_request,
            pull_request_ended: None,
        })
    });
    Some(BotRun {
        run: file.session.clone(),
        started_by: record.started_by,
        started: record.started,
        ended: record.ended,
        state: record.state,
        report: record.report,
        why: record.why,
        question: record.question,
        problems: record.problems,
        refusals: record.refusals,
        only_the_agents_sandbox: record.only_the_agents_sandbox,
        config_changes: record.config_changes,
        work,
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn record() -> BotRecord {
        BotRecord {
            bot: BotId {
                repo: None,
                name: "fix-ci".to_string(),
            },
            run: "2026-12-31-0900".to_string(),
            setup: Setup {
                permissions: serde_json::Value::Null,
                mcp: Vec::new(),
                library: true,
                notes: false,
                loop_name: None,
            },
            starts_at: None,
            started_by: StartedBy::You,
            started: "2026-12-31T09:00:00Z".to_string(),
            ended: None,
            state: BotRunState::Working,
            report: None,
            why: None,
            question: None,
            problems: Vec::new(),
            refusals: Vec::new(),
            only_the_agents_sandbox: None,
            config_changes: Vec::new(),
            commit: None,
            changes: None,
            asked_for: None,
            pull_request: None,
            outside: None,
            turns: 0,
            turns_with_no_tool: 0,
        }
    }

    #[test]
    fn the_first_thing_from_outside_stays() {
        let mut run = record();
        run.used_from_outside("the web".to_string());
        run.used_from_outside("a shell command".to_string());
        assert_eq!(run.outside.as_deref(), Some("the web"));
    }
}
