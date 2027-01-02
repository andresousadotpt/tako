use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;
use tako_protocol::definition::{
    CopyOf, DefinitionCreated, DefinitionKind, DefinitionPlace, NewDefinitionPlace,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::InvalidParamsData;
use tako_protocol::{RpcError, code};

use crate::arm_file_methods::{self, read_definitions};
use crate::daemon::Daemon;
use crate::definitions::arm::ARMS;
use crate::definitions::loop_file::LOOPS;
use crate::definitions::new_file::{self, FileText};
use crate::definitions::{Folder, Kind, Places, name, repo_folder, shipped_file};
use crate::params::field;
use crate::rules::repo;
use crate::rules::write::RepoEdit;
use crate::trust::files::TAKO_FOLDER;
use crate::trust::links::why_tako_ignores;
use crate::trust::record;
use crate::{atomic, loop_methods, trust_methods};

pub struct NewFile {
    pub name: String,
    pub place: NewDefinitionPlace,
    pub file: FileText,
}

pub async fn create(
    daemon: Arc<Daemon>,
    params: Option<Value>,
) -> Result<DefinitionCreated, RpcError> {
    let params = params.as_ref();
    let kind: DefinitionKind = field(params, "kind")?;
    let name: String = field(params, "name")?;
    let place: NewDefinitionPlace = field(params, "place")?;
    let copy_of: Option<CopyOf> = field(params, "copy_of")?;
    name::check(&name).map_err(|message| invalid("name", message))?;
    let path = match kind {
        DefinitionKind::Arm => {
            let file = match copy_of {
                Some(copy) => copied(&daemon, kind, &ARMS, copy, &name).await?,
                None => new_file::example_arm(&name),
            };
            save(&daemon, &ARMS, NewFile { name, place, file }).await?
        }
        DefinitionKind::Loop => {
            let copy = copy_of.ok_or_else(|| RpcError::invalid_params("copy_of"))?;
            let file = copied(&daemon, kind, &LOOPS, copy, &name).await?;
            save(&daemon, &LOOPS, NewFile { name, place, file }).await?
        }
    };
    match kind {
        DefinitionKind::Arm => arm_file_methods::notify_changed(&daemon),
        DefinitionKind::Loop => loop_methods::notify_changed(&daemon),
    }
    Ok(DefinitionCreated { path })
}

async fn copied<T: 'static>(
    daemon: &Arc<Daemon>,
    definition: DefinitionKind,
    kind: &'static Kind<T>,
    copy: CopyOf,
    name: &str,
) -> Result<FileText, RpcError> {
    let CopyOf {
        name: original,
        place,
    } = copy;
    let is_the_same_name = original == name;
    let missing = RpcError::not_found("file", &original);
    let folders = match &place {
        DefinitionPlace::Repo { folder, .. } => vec![folder.clone()],
        DefinitionPlace::Shipped | DefinitionPlace::Yours { .. } => Vec::new(),
    };
    let found = read_definitions(daemon, folders, move |home, trusted| {
        find(definition, kind, &original, &place, home, trusted)
    })
    .await?
    .ok_or(missing)?;
    Ok(if is_the_same_name {
        found
    } else {
        new_file::with_a_new_name(found, name)
    })
}

fn find<T>(
    definition: DefinitionKind,
    kind: &Kind<T>,
    name: &str,
    place: &DefinitionPlace,
    home: &Path,
    trusted: &[Folder],
) -> Option<FileText> {
    let (path, text) = if *place == DefinitionPlace::Shipped {
        let (file, text) = shipped_file(definition, name)?;
        (PathBuf::from(file), text.to_string())
    } else {
        let path = Places::read(home, trusted, kind)
            .listed()
            .find(|(listed, file)| listed == place && file.name == name && file.read.is_ok())
            .map(|(_, file)| file.path)?;
        let text = fs::read_to_string(&path).ok()?;
        (path, text)
    };
    let extension = path.extension()?.to_str()?.to_string();
    Some(FileText { text, extension })
}

pub async fn save<T: 'static>(
    daemon: &Arc<Daemon>,
    kind: &'static Kind<T>,
    new: NewFile,
) -> Result<PathBuf, RpcError> {
    if let NewDefinitionPlace::Repo { folder } = &new.place {
        if !folder.is_absolute() || !folder.is_dir() {
            return Err(RpcError::bad_folder(folder));
        }
        trust_methods::check_folders_never_checked(daemon, std::slice::from_ref(folder)).await;
    }
    let daemon = Arc::clone(daemon);
    tokio::task::spawn_blocking(move || match &new.place {
        NewDefinitionPlace::You => {
            let folder = daemon.config().home.join(kind.folder);
            write(&folder, kind, &new, |_| Ok(()))
        }
        NewDefinitionPlace::Repo { folder } => {
            let path = write(&repo_folder(folder, kind), kind, &new, |path| {
                let edit = RepoEdit {
                    before: None,
                    after: new.file.text.as_bytes().to_vec(),
                };
                trust_own_file(&daemon, folder, kind.folder, path, &edit)
            })?;
            trust_methods::check_now(&daemon, folder);
            Ok(path)
        }
    })
    .await
    .map_err(|error| RpcError::internal(error.to_string()))?
}

fn write<T>(
    folder: &Path,
    kind: &Kind<T>,
    new: &NewFile,
    before_it_is_there: impl FnOnce(&Path) -> Result<(), RpcError>,
) -> Result<PathBuf, RpcError> {
    let path = folder.join(format!("{}.{}", new.name, new.file.extension));
    let cant_write =
        |error| RpcError::internal(format!("tako can't write {}: {error}", path.display()));
    if let Some(taken) = new_file::file_with_this_name(folder, kind, &new.name) {
        return Err(RpcError::definition_taken(&new.name, taken));
    }
    (kind.parse)(&path, &new.file.text).map_err(|error| RpcError::internal(error.message))?;
    before_it_is_there(&path)?;
    fs::create_dir_all(folder).map_err(cant_write)?;
    match atomic::create_if_missing(&path, new.file.text.as_bytes()).map_err(cant_write)? {
        true => Ok(path),
        false => Err(RpcError::definition_taken(&new.name, path)),
    }
}

pub fn save_change<T>(
    daemon: &Daemon,
    kind: &Kind<T>,
    repo: Option<&Path>,
    (path, before): (&Path, &str),
    after: &str,
) -> Result<(), RpcError> {
    (kind.parse)(path, after).map_err(|error| RpcError::internal(error.message))?;
    if let Some(folder) = repo {
        let edit = RepoEdit {
            before: Some(before.as_bytes().to_vec()),
            after: after.as_bytes().to_vec(),
        };
        trust_own_file(daemon, folder, kind.folder, path, &edit)?;
    }
    atomic::replace_file(path, after.as_bytes()).map_err(|error| {
        RpcError::internal(format!("tako can't write {}: {error}", path.display()))
    })?;
    if let Some(folder) = repo {
        trust_methods::check_now(daemon, folder);
    }
    Ok(())
}

pub fn trust_own_file(
    daemon: &Daemon,
    folder: &Path,
    kind_folder: &str,
    path: &Path,
    edit: &RepoEdit,
) -> Result<(), RpcError> {
    let own = daemon.trust().repo_or_folder(folder);
    if let Some(why) = why_tako_ignores(folder, path, own) {
        return Err(invalid("place", why));
    }
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    let in_the_repo = [TAKO_FOLDER, kind_folder, &file_name].join("/");
    match repo::record_own_file(daemon, folder, &in_the_repo, edit) {
        Ok(true) => Ok(()),
        Ok(false) => Err(RpcError::not_trusted(folder, own)),
        Err(error) => Err(RpcError::internal(format!(
            "tako can't write the trust record: {error}"
        ))),
    }
}

pub fn remove_own_file(
    daemon: &Daemon,
    repo: Option<&RepoId>,
    kind_folder: &str,
    path: &Path,
) -> io::Result<()> {
    if let Some(repo) = repo {
        let file_name = path.file_name().unwrap_or_default().to_string_lossy();
        let in_the_repo = [TAKO_FOLDER, kind_folder, &file_name].join("/");
        let before = fs::read(path)?;
        let home = &daemon.config().home;
        daemon
            .trust()
            .change_records(|| record::record_own_removal(home, repo, &in_the_repo, &before))?;
    }
    fs::remove_file(path)
}

pub fn invalid(field: &str, message: String) -> RpcError {
    RpcError::new(code::INVALID_PARAMS, message).with_data(InvalidParamsData {
        field: field.to_string(),
    })
}
