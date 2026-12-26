use std::sync::Arc;

use serde_json::Value;
use tako_protocol::RpcError;
use tako_protocol::agent::PermissionMode;
use tako_protocol::arm::ArmId;
use tako_protocol::mode::{
    ArmModeOutcome, ModeOutcome, SessionSetModeParams, SessionSetModeResult,
};
use tako_protocol::types::SessionId;
use tokio::sync::oneshot;

use crate::arms::Command;
use crate::daemon::Daemon;
use crate::params::field;
use crate::scratch;
use crate::sessions::DEFAULT_MODE;

pub const PERMISSION_MODE_KEY: &str = "permission_mode";

pub fn default_mode(daemon: &Daemon) -> PermissionMode {
    let settings = daemon.settings();
    match settings.values.get(PERMISSION_MODE_KEY) {
        None => DEFAULT_MODE,
        Some(value) => serde_json::from_value(value.clone()).unwrap_or_else(|_| {
            tracing::warn!(%value, "permission_mode in settings.yaml isn't a mode");
            DEFAULT_MODE
        }),
    }
}

pub async fn set_session_mode(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<SessionSetModeResult, RpcError> {
    let params = SessionSetModeParams {
        session: field(params.as_ref(), "session")?,
        mode: field(params.as_ref(), "mode")?,
    };
    refuse_where_arms_only_read(&daemon, &params)?;
    let outcomes = tell_arms(&daemon, &params.session, params.mode).await;
    if no_arm_offers(&outcomes) {
        return Err(RpcError::mode_not_offered(params.mode));
    }
    daemon.set_session_mode(&params.session, params.mode);
    Ok(SessionSetModeResult { arms: outcomes })
}

fn refuse_where_arms_only_read(
    daemon: &Daemon,
    params: &SessionSetModeParams,
) -> Result<(), RpcError> {
    let file = daemon.session_file(&params.session)?;
    let scratch = scratch::own_folder(&daemon.config().home, &file);
    let Some(only_reads) = file.only_reads else {
        return Ok(());
    };
    if params.mode == PermissionMode::ReadOnly {
        return Ok(());
    }
    let refused = RpcError::mode_not_offered(params.mode);
    let user_home = daemon.config().agent_env.user_home.as_deref();
    Err(match only_reads.sentence(user_home, scratch.as_deref()) {
        Some(message) => RpcError { message, ..refused },
        None => refused,
    })
}

async fn tell_arms(
    daemon: &Daemon,
    session: &SessionId,
    mode: PermissionMode,
) -> Vec<ArmModeOutcome> {
    let arms = daemon.arms().of_session(session);
    let asks = arms.iter().map(|arm| ask_arm(daemon, arm, mode));
    let outcomes = futures::future::join_all(asks).await;
    outcomes.into_iter().flatten().collect()
}

pub fn tell_arms_later(daemon: &Arc<Daemon>, session: &SessionId, mode: PermissionMode) {
    let (daemon, session) = (Arc::clone(daemon), session.clone());
    tokio::spawn(async move { tell_arms(&daemon, &session, mode).await });
}

async fn ask_arm(daemon: &Daemon, arm: &ArmId, mode: PermissionMode) -> Option<ArmModeOutcome> {
    let (reply, outcome) = oneshot::channel();
    daemon
        .arms()
        .send(arm, Command::SetMode(mode, reply))
        .ok()?;
    outcome.await.ok()
}

fn no_arm_offers(outcomes: &[ArmModeOutcome]) -> bool {
    let any_took = outcomes.iter().any(|arm| arm.outcome.took());
    let any_not_offered = outcomes
        .iter()
        .any(|arm| arm.outcome == ModeOutcome::NotOffered);
    any_not_offered && !any_took
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(outcome: ModeOutcome) -> ArmModeOutcome {
        ArmModeOutcome {
            arm: ArmId("fake-1".to_string()),
            outcome,
            reason: None,
        }
    }

    #[test]
    fn a_mode_no_arm_offers_is_refused() {
        let outcomes = [
            outcome(ModeOutcome::NotOffered),
            outcome(ModeOutcome::SetByAgent),
        ];
        assert!(no_arm_offers(&outcomes));
    }

    #[test]
    fn one_arm_that_takes_the_mode_is_enough() {
        let outcomes = [
            outcome(ModeOutcome::NotOffered),
            outcome(ModeOutcome::AfterTurn),
        ];
        assert!(!no_arm_offers(&outcomes));
    }

    #[test]
    fn a_session_with_no_arms_takes_any_mode() {
        assert!(!no_arm_offers(&[]));
    }
}
