use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tako_protocol::arm::ArmId;
use tako_protocol::arm_file::ArmTool;
use tako_protocol::model::ModelSetting;
use tako_protocol::types::SessionId;
use tokio::time::Instant;

use crate::daemon::Daemon;
use crate::definitions::arm::Arm;

const AT_MOST: Duration = Duration::from_secs(2);
const LOOK_EVERY: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq)]
pub struct SameStart {
    agent: String,
    model: Option<ModelSetting>,
    tools: BTreeSet<ArmTool>,
    permissions: Value,
}

impl SameStart {
    pub fn of(arm: &Arm, agent: String, model: Option<ModelSetting>) -> SameStart {
        SameStart {
            agent,
            model,
            tools: arm.tools.clone(),
            permissions: arm.permissions.clone(),
        }
    }
}

#[derive(Debug, Default)]
pub struct CacheWarm {
    firsts: Vec<(SameStart, ArmId, Instant)>,
}

impl CacheWarm {
    pub fn started(&mut self, start: SameStart, arm: ArmId) {
        if self.first_of(&start).is_none() {
            self.firsts.push((start, arm, Instant::now()));
        }
    }

    pub async fn wait_for_the_first(&self, daemon: &Arc<Daemon>, start: &SameStart) {
        if let Some((_, arm, at)) = self.first_of(start) {
            until(*at + AT_MOST, || daemon.arms().has_worked(arm)).await;
        }
    }

    fn first_of(&self, start: &SameStart) -> Option<&(SameStart, ArmId, Instant)> {
        self.firsts.iter().find(|(own, ..)| own == start)
    }
}

pub fn result_is_hidden(daemon: &Daemon, session: &SessionId) -> bool {
    let task = daemon.task(session);
    task.is_some_and(|task| task.guess_to_wait_for().is_some())
}

async fn until(at_most: Instant, is_so: impl Fn() -> bool) {
    while !is_so() && Instant::now() < at_most {
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn start(agent: &str, tool: ArmTool) -> SameStart {
        SameStart {
            agent: agent.to_string(),
            model: None,
            tools: BTreeSet::from([tool]),
            permissions: Value::Null,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_rest_wait_for_the_first_update_or_two_seconds() {
        let began = Instant::now();
        let looks = Cell::new(0);
        let third_look = || looks.replace(looks.get() + 1) == 2;
        until(began + AT_MOST, third_look).await;
        assert_eq!(began.elapsed(), LOOK_EVERY * 2);
        until(began + AT_MOST, || false).await;
        assert_eq!(began.elapsed(), AT_MOST);
        until(began + AT_MOST, || false).await;
        assert_eq!(began.elapsed(), AT_MOST);
    }

    #[tokio::test]
    async fn only_arms_that_start_the_same_way_share_a_cache() {
        let mut warm = CacheWarm::default();
        let claude = start("claude", ArmTool::Read);
        warm.started(claude.clone(), ArmId("reader-1".to_string()));
        warm.started(claude.clone(), ArmId("reader-2".to_string()));
        let first = warm.first_of(&claude).map(|(_, arm, _)| arm.0.as_str());
        assert_eq!(first, Some("reader-1"));
        assert!(warm.first_of(&start("claude", ArmTool::Edit)).is_none());
        assert!(warm.first_of(&start("codex", ArmTool::Read)).is_none());
    }
}
