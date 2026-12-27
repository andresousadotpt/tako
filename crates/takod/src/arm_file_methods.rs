use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::arm_file::{ArmFile, ArmFileContent, ArmFileList, ArmFilePlace};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::types::Empty;
use tako_protocol::{RpcError, method};

use crate::daemon::Daemon;
use crate::definitions::arm::{ARMS, Arm};
use crate::definitions::{Arms, DefinitionFile, repo_files, shipped_arms, your_files};
use crate::params::field;
use crate::rules::repo::trusted_folders;
use crate::trust_methods;

pub async fn list(daemon: Arc<Daemon>, params: Option<Value>) -> Result<ArmFileList, RpcError> {
    let folders: Vec<PathBuf> = field(params.as_ref(), "folders")?;
    if let Some(folder) = folders.iter().find(|folder| !folder.is_absolute()) {
        return Err(RpcError::bad_folder(folder));
    }
    trust_methods::check_folders_never_checked(&daemon, &folders).await;
    let trusted = trusted_folders(&daemon, &folders)
        .into_iter()
        .map(|folder| {
            let own = daemon.trust().repo_or_folder(&folder);
            (folder, own)
        })
        .collect::<Vec<_>>();
    let home = daemon.config().home.clone();
    tokio::task::spawn_blocking(move || read_all(&home, &trusted))
        .await
        .map_err(|error| RpcError::internal(error.to_string()))
}

pub async fn arm_for(daemon: &Arc<Daemon>, folder: &Path, name: &str) -> Result<Arm, RpcError> {
    trust_methods::check_folders_never_checked(daemon, &[folder.to_path_buf()]).await;
    let trust = daemon.trust();
    let trusted = trust
        .is_trusted(folder)
        .then(|| (folder.to_path_buf(), trust.repo_or_folder(folder)));
    let home = daemon.config().home.clone();
    let arms = tokio::task::spawn_blocking(move || {
        let repo = trusted.map(|(folder, own)| repo_files(&folder, own, &ARMS));
        Arms::new(repo.unwrap_or_default(), your_files(&home, &ARMS))
    })
    .await
    .map_err(|error| RpcError::internal(error.to_string()))?;
    arms.for_name(name)
        .cloned()
        .ok_or_else(|| RpcError::not_found("arm file", name))
}

pub fn notify_changed(daemon: &Daemon) {
    daemon.notify_apps(method::ARM_FILE_CHANGED, Empty {});
}

fn read_all(home: &Path, trusted: &[(PathBuf, RepoOrFolder)]) -> ArmFileList {
    let shipped = shipped_arms().into_iter().map(shipped_file);
    let yours = your_files(home, &ARMS).into_iter().map(|file| {
        let path = file.path.clone();
        arm_file(file, ArmFilePlace::Yours { path })
    });
    let repos = trusted.iter().flat_map(|(folder, own)| {
        repo_files(folder, *own, &ARMS).into_iter().map(|file| {
            let (folder, path) = (folder.clone(), file.path.clone());
            arm_file(file, ArmFilePlace::Repo { folder, path })
        })
    });
    ArmFileList {
        files: shipped.chain(yours).chain(repos).collect(),
    }
}

fn shipped_file(arm: Arm) -> ArmFile {
    ArmFile {
        content: ArmFileContent::Arm(arm.fields()),
        name: arm.name,
        place: ArmFilePlace::Shipped,
    }
}

fn arm_file(file: DefinitionFile<Arm>, place: ArmFilePlace) -> ArmFile {
    ArmFile {
        name: file.name,
        place,
        content: match file.read {
            Ok(arm) => ArmFileContent::Arm(arm.fields()),
            Err(error) => ArmFileContent::Error(error),
        },
    }
}
