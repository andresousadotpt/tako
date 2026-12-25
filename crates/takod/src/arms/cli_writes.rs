use std::path::{Path, PathBuf};
use std::sync::Arc;

use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::code;
use tako_protocol::types::SessionId;

use super::write_lock::{WriteLock, Writer};
use super::writes::{self, NotStarted, SavedBefore, TurnIn};
use crate::daemon::Daemon;
use crate::plain_folders;
use crate::sessions::AttachedArm;

#[derive(Debug)]
pub struct CliWrites {
    session: SessionId,
    arm: ArmId,
    folder: PathBuf,
    before: Option<String>,
    _lock: WriteLock,
}

pub struct Started {
    pub writes: CliWrites,
    pub saved: Option<SavedBefore>,
}

impl CliWrites {
    pub async fn start(
        daemon: &Arc<Daemon>,
        session: &SessionId,
        arm: &ArmId,
        folder: &Path,
    ) -> Result<Started, RpcError> {
        let lock = writes::lock_now(daemon, folder, Writer::Arm(arm.clone()))?;
        let turn = TurnIn {
            daemon,
            session,
            arm,
            folder,
        };
        let saved = save_unless_arms_only_read(daemon, &turn).await?;
        let writes = CliWrites {
            session: session.clone(),
            arm: arm.clone(),
            folder: folder.to_path_buf(),
            before: saved.as_ref().map(|saved| saved.commit().to_string()),
            _lock: lock,
        };
        Ok(Started { writes, saved })
    }

    pub fn again(daemon: &Daemon, attached: &AttachedArm) -> Option<CliWrites> {
        let folder = attached.your_folder.clone()?;
        Some(CliWrites {
            session: attached.session.clone(),
            arm: attached.arm.clone(),
            before: attached.before_cli.clone(),
            _lock: writes::lock_again(daemon, &folder, &attached.arm),
            folder,
        })
    }

    pub fn before(&self) -> Option<&str> {
        self.before.as_deref()
    }

    pub fn remember(&self, daemon: &Daemon, saved: &SavedBefore) {
        self.turn(daemon).remember(saved);
    }

    pub async fn end(&self, daemon: &Daemon) {
        if let Some(before) = &self.before {
            let _ = self.turn(daemon).save_after(before).await;
        }
    }

    fn turn<'a>(&'a self, daemon: &'a Daemon) -> TurnIn<'a> {
        TurnIn {
            daemon,
            session: &self.session,
            arm: &self.arm,
            folder: &self.folder,
        }
    }
}

async fn save_unless_arms_only_read(
    daemon: &Arc<Daemon>,
    turn: &TurnIn<'_>,
) -> Result<Option<SavedBefore>, RpcError> {
    if plain_folders::arms_of_the_session_only_read_in(daemon, turn.session, turn.folder) {
        return Ok(None);
    }
    match turn.save_before().await {
        Ok(saved) => Ok(Some(saved)),
        Err(NotStarted::HoldsTooMuch(folder)) => {
            plain_folders::holds_too_much(daemon, turn.session, &folder);
            Ok(None)
        }
        Err(NotStarted::CantSave(message)) => Err(RpcError::new(code::CANT_SAVE_A_COPY, message)),
    }
}
