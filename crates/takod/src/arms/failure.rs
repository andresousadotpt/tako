use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::arm::{ArmFailed, ArmId};
use tako_protocol::{code, method};

use super::signed_out::{self, Said};
use crate::acp::process::AgentProcess;
use crate::activity;
use crate::agents::start::NotReady;
use crate::bots;
use crate::daemon::Daemon;
use crate::daemon::arm_records::WayBack;
use crate::loops;
use crate::loops::record::RunArmState;
use crate::sign_in;
use crate::timestamp;

pub struct Failure {
    pub code: i32,
    pub message: String,
    pub details: Option<String>,
}

impl From<NotReady> for Failure {
    fn from(not_ready: NotReady) -> Failure {
        Failure {
            code: code::AGENT_NOT_READY,
            message: not_ready.reason,
            details: not_ready.details,
        }
    }
}

impl From<RpcError> for Failure {
    fn from(error: RpcError) -> Failure {
        Failure {
            code: error.code,
            message: error.message,
            details: None,
        }
    }
}

pub struct Failing<'a> {
    pub arm: &'a ArmId,
    pub agent: &'a str,
    pub shown_name: &'a str,
    pub process: Option<&'a AgentProcess>,
}

impl Failing<'_> {
    pub fn arm_failed(&self, daemon: &Arc<Daemon>, failure: &Failure, way_back: WayBack) {
        let shown = self.shown(daemon, failure);
        activity::turn_failed(daemon, self.arm, &shown.message);
        bots::run::failed(daemon, self.arm, &shown.message);
        if daemon.arm_failed(shown, way_back) {
            super::drain(daemon, self.agent);
        }
        loops::runner::arm_ended(daemon, self.arm, RunArmState::Failed);
    }

    pub fn arm_didnt_come_back(&self, daemon: &Arc<Daemon>, failure: &Failure) {
        daemon.arm_didnt_come_back(self.shown(daemon, failure));
    }

    pub fn turn_failed(&self, daemon: &Arc<Daemon>, failure: &Failure) {
        let shown = self.shown(daemon, failure);
        activity::turn_failed(daemon, self.arm, &shown.message);
        bots::run::failed(daemon, self.arm, &shown.message);
        daemon.notify_apps(method::ARM_TURN_FAILED, shown);
    }

    fn shown(&self, daemon: &Arc<Daemon>, failure: &Failure) -> ArmFailed {
        let known_values = daemon.secret_values();
        let said = Said {
            agent: self.agent,
            shown_name: self.shown_name,
            code: failure.code,
            message: &failure.message,
        };
        let shown = signed_out::shown(&said, &known_values);
        if shown.code == code::AGENT_SIGNED_OUT {
            sign_in::note_signed_out(daemon, self.agent);
        }
        ArmFailed {
            arm: self.arm.clone(),
            code: shown.code,
            message: shown.message,
            stderr: self
                .process
                .map(|process| process.last_stderr_lines(&known_values))
                .or_else(|| failure.details.clone())
                .unwrap_or_default(),
            at: timestamp::now(),
        }
    }
}
