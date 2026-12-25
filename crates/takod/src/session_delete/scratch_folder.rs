use std::io;

use tako_protocol::RpcError;
use tako_protocol::session::{ScratchFiles, SessionDeleteParams};

use crate::daemon::Daemon;
use crate::scratch::removal::SetAside;
use crate::scratch::{self, loss};
use crate::session_methods::in_background;
use crate::sessions::file::SessionFile;

pub enum Taken {
    Nothing,
    Aside(SetAside),
    Unconfirmed,
}

pub async fn files_to_lose(
    daemon: &Daemon,
    file: &SessionFile,
) -> Result<Option<ScratchFiles>, RpcError> {
    let home = daemon.config().home.clone();
    let Some(folder) = scratch::own_folder(&home, file) else {
        return Ok(None);
    };
    in_background(move || loss::of(&home, &folder))
        .await?
        .map_err(|error| cant_delete(&error))
}

pub fn is_confirmed(lost: &ScratchFiles, params: &SessionDeleteParams) -> bool {
    params
        .discard
        .iter()
        .any(|seen| seen.worktree == lost.folder && seen.revision == lost.revision)
}

pub async fn take_if_confirmed(
    daemon: &Daemon,
    file: &SessionFile,
    params: &SessionDeleteParams,
) -> Result<Taken, RpcError> {
    if !file.has_scratch_folder {
        return Ok(Taken::Nothing);
    }
    let (home, session) = (daemon.config().home.clone(), file.session.clone());
    let confirmed = params.clone();
    in_background(move || {
        let Some(aside) = SetAside::take(&home, &session)? else {
            return Ok(Taken::Nothing);
        };
        match aside.lost() {
            Ok(lost) if lost.iter().all(|lost| is_confirmed(lost, &confirmed)) => {
                Ok(Taken::Aside(aside))
            }
            Ok(_) => {
                aside.put_back();
                Ok(Taken::Unconfirmed)
            }
            Err(error) => {
                aside.put_back();
                Err(error)
            }
        }
    })
    .await?
    .map_err(|error| cant_delete(&error))
}

pub async fn finish(taken: Taken, is_deleted: bool) {
    let Taken::Aside(aside) = taken else {
        return;
    };
    let finished = in_background(move || {
        if is_deleted {
            aside.delete();
        } else {
            aside.put_back();
        }
    });
    if let Err(error) = finished.await {
        tracing::warn!(%error, "can't finish with a scratch folder");
    }
}

fn cant_delete(error: &io::Error) -> RpcError {
    RpcError::internal(format!("Can't delete the scratch folder: {error}"))
}

#[cfg(test)]
mod tests;
