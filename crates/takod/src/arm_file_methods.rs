use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::arm_file::{ArmFile, ArmFileContent, ArmFileList};
use tako_protocol::definition::DefinitionPlace;
use tako_protocol::types::Empty;
use tako_protocol::{RpcError, method};

use crate::daemon::Daemon;
use crate::definitions::arm::{ARMS, Arm};
use crate::definitions::{Arms, Folder, Places, shipped_arms};
use crate::params::field;
use crate::rules::repo::trusted_folders;
use crate::trust_methods;

pub async fn list(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ArmFileList, RpcError> {
    let folders: Vec<PathBuf> = field(params.as_ref(), "folders")?;
    let read = |home: &Path, trusted: &[Folder]| Places::read(home, trusted, &ARMS);
    let arms = read_definitions(&daemon, folders, read).await?;
    let others = arms.listed().map(|(place, file)| ArmFile {
        name: file.name,
        place,
        content: match file.read {
            Ok(arm) => ArmFileContent::Arm(arm.fields()),
            Err(error) => ArmFileContent::Error(error),
        },
    });
    Ok(ArmFileList {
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

pub async fn arm_for(daemon: &Arc<Daemon>, folder: &Path, name: &str) -> Result<Arm, RpcError> {
    let read = |home: &Path, trusted: &[Folder]| Places::read(home, trusted, &ARMS);
    let found = read_definitions(daemon, vec![folder.to_path_buf()], read).await?;
    let repo = found
        .repos
        .into_iter()
        .flat_map(|repo| repo.files)
        .collect();
    Arms::new(repo, found.yours)
        .for_name(name)
        .cloned()
        .ok_or_else(|| RpcError::not_found("arm file", name))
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
