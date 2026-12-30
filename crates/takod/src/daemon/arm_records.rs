use serde_json::Value;
use tako_protocol::arm::{ArmFailed, ArmId, ArmParams};
use tako_protocol::{RpcError, method};

use super::Daemon;
use crate::arms::queued::QueuedPrompt;
use crate::arms::{self, Commands, Failed, Restored};
use crate::session_methods;
use crate::sessions::AttachedArm;
use crate::sessions::file::{ArmRecord, SessionFile};
use crate::tasks;

#[derive(Debug, Default)]
pub struct WayBack {
    pub retry: Option<QueuedPrompt>,
    pub loses_agent_session: bool,
}

pub struct Wanted<'a> {
    pub record: &'a ArmRecord,
    pub new_prompt: Option<&'a str>,
}

pub enum Claim {
    Taken,
    Won(Box<Won>),
}

pub struct Won {
    pub file: SessionFile,
    pub record: ArmRecord,
    pub commands: Commands,
    pub shown_prompt: Option<Value>,
}

impl Daemon {
    pub fn save_arm_queue(&self, arm: &ArmId) {
        let changed = {
            let mut shared = self.shared();
            let Some(queue) = self.arms.queue_of(arm) else {
                return;
            };
            let Some((_, record)) = shared.sessions.record(arm) else {
                return;
            };
            if record.queue == queue {
                return;
            }
            let starts_or_ends_the_wait = record.queue.is_empty() != queue.is_empty();
            shared
                .sessions
                .change_arm(arm, |record| record.queue = queue)
                .filter(|_| starts_or_ends_the_wait)
        };
        if let Some(file) = changed {
            self.notify_session_changed(&file);
        }
    }

    pub fn save_attached(&self, arm: &ArmId) {
        let changed = {
            let mut shared = self.shared();
            let attached = self.arms.attached(arm);
            shared.sessions.change_arm(arm, |record| {
                record.attached = attached.as_ref().map(|attached| attached.holder);
                record.before_cli = attached.and_then(|attached| attached.before_cli);
            })
        };
        if let Some(file) = changed {
            self.arm_record_changed(&file);
        }
    }

    pub fn attached_arms(&self) -> Vec<AttachedArm> {
        self.shared().sessions.attached_arms()
    }

    pub fn arm_failed(&self, failed: ArmFailed, way_back: WayBack) -> bool {
        let (ended, changed) = self.end_arm(&failed.arm, way_back, Some(&failed));
        self.notify_failure(failed, changed);
        ended.lets_others_go_on
    }

    pub fn arm_restarts(&self, arm: &ArmId, way_back: WayBack) -> bool {
        self.end_arm(arm, way_back, None).0.lets_others_go_on
    }

    fn end_arm(
        &self,
        arm: &ArmId,
        way_back: WayBack,
        failure: Option<&ArmFailed>,
    ) -> (Failed, Option<SessionFile>) {
        let (ended, changed) = {
            let mut shared = self.shared();
            let ended = self.arms.fail(arm, way_back.retry).unwrap_or_default();
            let changed = shared.sessions.change_arm(arm, |record| {
                record.queue.clone_from(&ended.queue);
                record.failure = failure.cloned();
                if way_back.loses_agent_session {
                    record.agent_session = None;
                }
            });
            (ended, changed)
        };
        tasks::arm_ended(self, arm);
        (ended, changed)
    }

    pub fn arm_didnt_come_back(&self, failed: ArmFailed) {
        let changed = {
            let mut shared = self.shared();
            if self.arms.is_running(&failed.arm) {
                return;
            }
            shared
                .sessions
                .change_arm(&failed.arm, |record| record.failure = Some(failed.clone()))
        };
        self.notify_failure(failed, changed);
    }

    pub fn claim_arm(&self, wanted: &Wanted) -> Result<Claim, RpcError> {
        let arm = &wanted.record.arm;
        let won = {
            let mut shared = self.shared();
            let (file, record) = shared
                .sessions
                .record(arm)
                .ok_or_else(|| arms::arm_not_found(arm))?;
            self.arms.refuse_attached(arm)?;
            file.refuse_during_a_save()?;
            if self.arms.is_running(arm) || record.failure != wanted.record.failure {
                return Ok(Claim::Taken);
            }
            let new_prompt = wanted
                .new_prompt
                .map(|text| arms::queued(self, QueuedPrompt::Yours(text.to_string())));
            let shown_prompt = new_prompt.as_ref().and_then(|new| new.shown.clone());
            let record = record.clone();
            let commands = self.arms.restore(Restored {
                session: &file.session,
                repo: &record.repo,
                agent: &record.agent,
                arm,
                queue: record
                    .queue
                    .iter()
                    .map(|prompt| arms::queued(self, prompt.clone()))
                    .collect(),
                new_prompt,
                has_failed: record.failure.is_some(),
            })?;
            let queue = self.arms.queue_of(arm).unwrap_or_default();
            let changed = shared.sessions.change_arm(arm, |record| {
                record.failure = None;
                record.queue = queue;
            });
            Won {
                file: changed.ok_or_else(|| arms::arm_not_found(arm))?,
                record,
                commands,
                shown_prompt,
            }
        };
        self.arm_record_changed(&won.file);
        Ok(Claim::Won(Box::new(won)))
    }

    pub fn arm_waits_for_fetch(&self, arm: &ArmId, waits: bool) {
        self.arms.set_waits_for_fetch(arm, waits);
        let file = self
            .shared()
            .sessions
            .record(arm)
            .map(|(file, _)| file.clone());
        if let Some(file) = file {
            self.arm_record_changed(&file);
        }
    }

    pub fn arm_has_started_again(&self, arm: &ArmId) {
        self.arms.has_started_again(arm);
        self.send_session_states(&mut self.shared());
    }

    pub fn stop_failed_arm(&self, arm: &ArmId) -> bool {
        let changed = {
            let mut shared = self.shared();
            let has_failed = shared
                .sessions
                .record(arm)
                .is_some_and(|(_, record)| record.failure.is_some());
            if !has_failed || self.arms.is_running(arm) {
                return false;
            }
            self.arms.forget_history(arm);
            shared.sessions.change_arm(arm, |record| {
                record.agent_session = None;
                record.old_thread = None;
                record.queue.clear();
                record.failure = None;
            })
        };
        if let Some(file) = changed {
            self.arm_record_changed(&file);
        }
        self.notify_apps(method::ARM_STOPPED, ArmParams { arm: arm.clone() });
        true
    }

    pub fn forget_failure(&self, arm: &ArmId) {
        let changed = {
            let mut shared = self.shared();
            self.arms.forget_history(arm);
            shared
                .sessions
                .change_arm(arm, |record| record.failure = None)
        };
        if let Some(file) = changed {
            self.arm_record_changed(&file);
        }
    }

    pub fn arm_config_changed(&self, arm: &ArmId) {
        let file = {
            let shared = self.shared();
            shared.sessions.record(arm).map(|(file, _)| file.clone())
        };
        if let Some(file) = file {
            self.notify_session_changed(&file);
        }
    }

    fn notify_failure(&self, failed: ArmFailed, changed: Option<SessionFile>) {
        if let Some(file) = &changed {
            self.notify_session_changed(file);
        }
        let mut shared = self.shared();
        shared.notify_apps(method::ARM_FAILED, failed);
        self.send_session_states(&mut shared);
    }

    fn arm_record_changed(&self, file: &SessionFile) {
        self.notify_session_changed(file);
        self.send_session_states(&mut self.shared());
    }

    pub(super) fn notify_session_changed(&self, file: &SessionFile) {
        self.notify_apps(method::SESSION_CHANGED, session_methods::info(self, file));
        self.worktrees.plan_again();
    }
}
