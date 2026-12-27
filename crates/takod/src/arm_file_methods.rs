use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::arm_file::{ArmFile, ArmFileContent, ArmFileList};
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::types::{Empty, SessionId};
use tako_protocol::{RpcError, method};

use crate::arm_off_methods;
use crate::daemon::Daemon;
use crate::definitions::arm::{ARMS, Arm};
use crate::definitions::{Arms, Folder, Places, shipped_arms};
use crate::params::field;
use crate::rules::repo::trusted_folders;
use crate::trust_methods;

pub async fn list(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ArmFileList, RpcError> {
    let folders: Vec<PathBuf> = field(params.as_ref(), "folders")?;
    let session: Option<SessionId> = field(params.as_ref(), "session")?;
    let read = |home: &Path, trusted: &[Folder]| Places::read(home, trusted, &ARMS);
    let arms = read_definitions(&daemon, folders.clone(), read).await?;
    let others = arms.listed().map(|(place, file)| ArmFile {
        name: file.name,
        place,
        content: match file.read {
            Ok(arm) => ArmFileContent::Arm(arm.fields()),
            Err(error) => ArmFileContent::Error(error),
        },
    });
    let not_trusted = folders
        .iter()
        .filter(|folder| needs_your_trust(&daemon, folder))
        .cloned()
        .collect();
    let off = arm_off_methods::arms_off(&daemon, session.as_ref(), folders).await?;
    Ok(ArmFileList {
        off,
        not_trusted,
        files: shipped_arms()
            .into_iter()
            .map(shipped_file)
            .chain(others)
            .collect(),
    })
}

pub async fn read_definitions<T: Send + 'static>(
    daemon: &Arc<Daemon>,
    folders: Vec<PathBuf>,
    read: impl FnOnce(&Path, &[Folder]) -> T + Send + 'static,
) -> Result<T, RpcError> {
    if let Some(folder) = folders.iter().find(|folder| !folder.is_absolute()) {
        return Err(RpcError::bad_folder(folder));
    }
    trust_methods::check_folders_never_checked(daemon, &folders).await;
    let trusted: Vec<Folder> = trusted_folders(daemon, &folders)
        .into_iter()
        .map(|folder| {
            let own = daemon.trust().repo_or_folder(&folder);
            (folder, own)
        })
        .collect();
    let home = daemon.config().home.clone();
    tokio::task::spawn_blocking(move || read(&home, &trusted))
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

pub async fn arm_for(
    daemon: &Arc<Daemon>,
    session: &SessionId,
    folder: &Path,
    name: &str,
) -> Result<Arm, RpcError> {
    let read = |home: &Path, trusted: &[Folder]| Places::read(home, trusted, &ARMS);
    let found = read_definitions(daemon, vec![folder.to_path_buf()], read).await?;
    let repo = found
        .repos
        .into_iter()
        .flat_map(|repo| repo.files)
        .collect();
    let folders = vec![folder.to_path_buf()];
    let off = arm_off_methods::arms_off(daemon, Some(session), folders).await?;
    Arms::new(repo, found.yours)
        .without(off.into_iter().map(|off| off.name).collect())
        .for_name(name)
        .cloned()
        .ok_or_else(|| RpcError::not_found("arm file", name))
}

fn needs_your_trust(daemon: &Daemon, folder: &Path) -> bool {
    let known = daemon.trust().known(folder);
    known.is_some_and(|known| known.state.needs_an_answer())
}

pub fn notify_changed(daemon: &Daemon) {
    daemon.notify_apps(method::ARM_FILE_CHANGED, Empty {});
}

fn shipped_file(arm: Arm) -> ArmFile {
    ArmFile {
        content: ArmFileContent::Arm(arm.fields()),
        name: arm.name,
        place: DefinitionPlace::Shipped,
    }
}
