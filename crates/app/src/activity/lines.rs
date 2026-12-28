use std::collections::HashMap;

use jiff::tz::TimeZone;
use tako_app::live_sessions::LiveSession;
use tako_protocol::activity::{ActivityRow, HowItEnded, TurnState};
use tako_protocol::agent::{Agent, shown_name};
use tako_protocol::arm::ArmId;
use tako_protocol::permission::PermissionAsked;
use tako_protocol::session::SessionArm;
use tako_protocol::storage::RepoId;
use tako_terminal::visible;

use crate::labels::{self, activity as texts};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    NeedsYou,
    Works,
    Failed,
    Ended,
    Waits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub time: Option<String>,
    pub name: String,
    pub repo: Option<RepoId>,
    pub text: String,
    pub tone: Tone,
    pub arm: ArmId,
    pub turns_after: Option<usize>,
}

pub struct Reading<'a> {
    pub live: &'a LiveSession,
    pub prompts: Vec<&'a PermissionAsked>,
    pub agents: &'a [Agent],
    pub zone: &'a TimeZone,
}

pub fn actions(live: &LiveSession) -> u32 {
    live.activity().map(|row| row.actions).sum()
}

pub fn lines(reading: &Reading<'_>) -> Vec<Line> {
    let mut turns_after: HashMap<&ArmId, usize> = HashMap::new();
    let mut turns: Vec<Line> = reading
        .live
        .activity()
        .rev()
        .map(|row| {
            let after = turns_after.entry(&row.arm).or_default();
            let line = reading.turn(row, *after);
            *after += 1;
            line
        })
        .collect();
    turns.reverse();
    let arms = reading.live.info().arms.iter();
    turns.extend(arms.filter_map(|arm| reading.waiting(arm)));
    turns
}

pub fn one_to_show(lines: &[Line]) -> Option<&Line> {
    let needs_you = lines.iter().rfind(|line| line.tone == Tone::NeedsYou);
    let newest = lines.iter().rfind(|line| line.tone != Tone::Waits);
    needs_you.or(newest).or(lines.last())
}

impl Reading<'_> {
    fn turn(&self, row: &ActivityRow, turns_after: usize) -> Line {
        let task = self.live.info().task.as_ref();
        let is_hidden = task.is_some_and(|task| task.hides(&row.arm));
        let (text, tone) = match &row.state {
            TurnState::Works { .. } if is_hidden => self.works(&row.arm, None),
            TurnState::Works { does } => self.works(&row.arm, does.as_deref()),
            TurnState::Ended(turn) => {
                let tone = match turn.how {
                    HowItEnded::Failed => Tone::Failed,
                    HowItEnded::Done | HowItEnded::Stopped => Tone::Ended,
                };
                let text = if is_hidden {
                    texts::ended_with_no_details(turn.how).to_string()
                } else {
                    texts::ended(turn, row.repos.len())
                };
                (text, tone)
            }
        };
        let repo = match row.repos.as_slice() {
            [repo] => Some(repo.clone()),
            _ => None,
        };
        Line {
            time: Some(labels::clock(&row.at, self.zone)),
            name: visible(&row.name),
            repo,
            text,
            tone,
            arm: row.arm.clone(),
            turns_after: Some(turns_after),
        }
    }

    fn works(&self, arm: &ArmId, does: Option<&str>) -> (String, Tone) {
        if let Some(asked) = self.prompts.iter().find(|asked| asked.arm == *arm) {
            return (texts::asks(arm, &asked.tool_call), Tone::NeedsYou);
        }
        let info = self.live.arm_info(arm);
        if let Some(pause) = info.and_then(|info| info.paused.as_ref()) {
            let until = pause.until.as_deref();
            let until = until.map(|until| labels::clock(until, self.zone));
            let agent = shown_name(self.agents, &pause.agent);
            return (texts::paused(agent, until.as_deref()), Tone::NeedsYou);
        }
        let text = does.map_or_else(|| texts::WORKING.to_string(), texts::does);
        (text, Tone::Works)
    }

    fn waiting(&self, arm: &SessionArm) -> Option<Line> {
        let writer = arm.waits_for.as_ref()?;
        Some(Line {
            time: None,
            name: self.name_of(&arm.arm),
            repo: None,
            text: texts::waits_for(&self.whom_it_waits_for(writer)),
            tone: Tone::Waits,
            arm: arm.arm.clone(),
            turns_after: None,
        })
    }

    fn name_of(&self, arm: &ArmId) -> String {
        self.name_in_the_loop(arm).unwrap_or_else(|| arm.0.clone())
    }

    fn whom_it_waits_for(&self, arm: &ArmId) -> String {
        match self.name_in_the_loop(arm) {
            Some(name) => format!("the {name}"),
            None => arm.0.clone(),
        }
    }

    fn name_in_the_loop(&self, arm: &ArmId) -> Option<String> {
        let task = self.live.info().task.as_ref()?;
        task.run.as_ref()?.name_of(arm).map(visible)
    }
}
